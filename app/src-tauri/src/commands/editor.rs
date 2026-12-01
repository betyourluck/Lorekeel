//! パッケージエディタ (spec 28) と AI 編集 (spec 29) の command。

use std::path::{Path, PathBuf};

use llm_client::{LlmClient, LlmConfig};
use serde::Serialize;
use tauri::Manager;
use tokio::sync::Mutex;

use crate::{edit_assist, editor, editor_lint, editor_vocab, update};
use crate::commands::build::BuildJobState;
use crate::commands::saves::resolve_pkg_dir;
use crate::session::SharedSession;
use crate::usage::UsageState;

/// spec 28: 編集モードの編集ルート (`open_editor` が登録)。読み書き command は**相対パス
/// だけ**を受けてここから解決する — 保存の瞬間に選択パッケージが替わっていた、という
/// TOCTOU を構造的に消す (frontend がフルパスを毎回渡す形にしない)。
///
/// **newtype であること (型エイリアス不可)**: Tauri の `manage()` は TypeId をキーに
/// state を引くので、`type X = Mutex<Option<PathBuf>>` だと同型の `GuestAssetRoot` と
/// 衝突して**起動時 panic** ("state for type … is already being managed")。テストは
/// builder を通らないので緑のまま、実機の初回起動だけが落ちる (failures #89)。
pub(crate) struct EditorRoot(pub(crate) Mutex<Option<PathBuf>>);

/// AI 編集 (spec 29) の取り消しフラグ。`edit_assist_cancel` が立て、ループの周回境界で効く
/// (飛行中の 1 呼び出しは完走)。実行開始時に下ろす。newtype なのは EditorRoot と同じ理由 (#89)。
pub(crate) struct EditAssistCancel(pub(crate) std::sync::atomic::AtomicBool);

/// AI 編集の返り (spec 29 B 節)。`text` は作業バッファ (診断 error が残っても差し替える = 決定 9)。
#[derive(Serialize)]
pub(crate) struct EditAssistView {
    pub(crate) text: String,
    pub(crate) changed: bool,
    pub(crate) summary: String,
    pub(crate) calls: Vec<harness::edit_assist::CallLog>,
    pub(crate) diagnostics: Vec<harness::edit_assist::Diag>,
    pub(crate) iterations: u32,
    pub(crate) prompt_tokens: u64,
    pub(crate) completion_tokens: u64,
    pub(crate) cache_read: u64,
    pub(crate) stopped: Option<harness::edit_assist::Stopped>,
    /// 使ったモデル (GM 設定か `EDITOR_LLM_*` か)。
    pub(crate) model: String,
}

/// AI 編集を 1 依頼ぶん回す (spec 29 Phase C)。初期バッファは frontend が渡す (エディタの現在本文、
/// 未保存込み = ディスクから作らない)。LLM はディスクに書かず、返りの `text` を frontend が
/// CodeMirror へ未保存として入れる。進行は `edit-assist-progress` イベント (1 呼び出し 1 行)。
#[tauri::command]
pub(crate) async fn edit_assist_run(
    app: tauri::AppHandle,
    target_rel: String,
    initial_text: String,
    instruction: String,
    editor_root: tauri::State<'_, EditorRoot>,
    cancel: tauri::State<'_, EditAssistCancel>,
) -> Result<EditAssistView, String> {
    use harness::edit_assist as ea;
    use tauri::Emitter;
    let root = {
        let guard = editor_root.0.lock().await;
        guard.clone().ok_or_else(|| "編集モードではありません".to_string())?
    };
    if instruction.trim().is_empty() {
        return Err("指示が空です".into());
    }
    let entries = editor::list_files(&root);
    let Some(kind) = edit_assist::kind_of(&entries, &target_rel) else {
        return Err(format!("`{target_rel}` は編集対象の一覧にありません"));
    };
    let files: Vec<String> = entries.iter().map(|e| e.rel_path.clone()).collect();
    let vocab = editor_vocab::build_vocabulary(&root);
    let req = ea::EditRequest {
        kind: kind.clone(),
        target_rel: target_rel.clone(),
        files: files.clone(),
        keys_table: edit_assist::keys_table(&vocab, &kind),
        ids_table: edit_assist::ids_table(&vocab),
        instruction,
        initial_text: initial_text.clone(),
    };
    let (client, model) = editor_client(&app)?;
    cancel.0.store(false, std::sync::atomic::Ordering::Relaxed);
    let mut session = edit_assist::EditSession::new(&root, &target_rel, &kind, files, &initial_text);
    let messages = ea::build_messages(&req);
    let mut progress = |line: String| {
        let _ = app.emit("edit-assist-progress", line);
    };
    let out = ea::run_edit_loop(&client, messages, ea::tool_specs(), &mut session, &initial_text, &cancel.0, &mut progress)
        .await
        .map_err(|e| e.to_string())?;
    Ok(EditAssistView {
        text: out.text,
        changed: out.changed,
        summary: out.summary,
        calls: out.calls,
        diagnostics: out.diagnostics,
        iterations: out.iterations,
        prompt_tokens: out.prompt_tokens,
        completion_tokens: out.completion_tokens,
        cache_read: out.cache_read,
        stopped: out.stopped,
        model,
    })
}

/// 実行中の AI 編集を取り消す (次の周回境界で止まる)。
#[tauri::command]
pub(crate) async fn edit_assist_cancel(cancel: tauri::State<'_, EditAssistCancel>) -> Result<(), String> {
    cancel.0.store(true, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

/// AI 編集と AI 組み立てのモデル: `EDITOR_LLM_*` があればそれ、無ければ GM の設定
/// (spec 29 決定 10 / spec 38 決定 14)。呼び出しのたびに env を読む = 設定の変更は次の実行から効く。
/// 利用量は spec 30 の `editor` 役に載る。返りの 2 つ目は使うモデル名 (画面に出す)。
pub(crate) fn editor_client(app: &tauri::AppHandle) -> Result<(LlmClient, String), String> {
    let base = LlmConfig::from_env().map_err(|e| e.to_string())?;
    let config = LlmConfig::editor_from_env(&base).map_err(|e| e.to_string())?.unwrap_or(base);
    let model = config.model.clone();
    let client = LlmClient::new(config)
        .map_err(|e| e.to_string())?
        .with_role("editor")
        .with_usage_sink(app.state::<UsageState>().sink());
    Ok((client, model))
}

// =============================================================================
// パッケージエディタ (spec 28 Phase A) — 編集モード
// =============================================================================

/// `open_editor` の返り。ファイル一覧と、書庫由来か (バッジと初回保存のフォーク確認の素)。
/// `media` は**参照専用**の一覧 (images/ audios/ のアセット ID) — 編集経路には入らない。
#[derive(Serialize)]
pub(crate) struct EditorOpenView {
    pub(crate) files: Vec<editor::EditorFileEntry>,
    pub(crate) media: Vec<editor::EditorFileEntry>,
    pub(crate) from_site: bool,
    /// 正規化した編集ルートの絶対パス。frontend はここに rel_path を継いで
    /// `convertFileSrc` でサムネイルを描く (プレイ中パッケージとは限らないので必要)。
    pub(crate) root: String,
}

/// 卓 (multiplayer) がアクティブか。編集モードとの排他 (spec 28) — パッケージの中身は
/// `package_match` / relay キャッシュの鍵なので、卓の最中に変わると卓が黙って壊れる。
/// 一次ガードは frontend (鉛筆トグル / 卓開始の disable)、これは二層目の安全網
/// (`update_site_package` のプレイ中ガードと同型)。**ホスト側しか見えない** —
/// participants はホストの session にだけあり、ゲストの卓状態は frontend しか知らない
/// (GuestAssetRoot は解除経路が無く、卓の生死シグナルには使えない)。
pub(crate) async fn table_is_active(session: &SharedSession) -> bool {
    session.lock().await.as_ref().is_some_and(|s| !s.participants.is_empty())
}

/// 編集モードに入る: 編集ルートを登録してファイル一覧を返す。
#[tauri::command]
pub(crate) async fn open_editor(
    app: tauri::AppHandle,
    path: String,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
    job: tauri::State<'_, BuildJobState>,
) -> Result<EditorOpenView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は編集モードに入れません".into());
    }
    // 編集モードを出入りしたら組み立ての変更セットは捨てる (spec 38 C — 行き先が変わりうる)。
    if let Some(j) = job.0.lock().await.take() {
        j.discard();
    }
    let dir = resolve_pkg_dir(&path);
    if !dir.join("package.yaml").is_file() {
        return Err(format!("package.yaml が見つかりません: {}", dir.display()));
    }
    let canon = dir.canonicalize().map_err(|e| format!("フォルダを開けません: {e}"))?;
    let from_site = update::source_meta_path(&canon).is_some();
    let files = editor::list_files(&canon);
    let media = editor::list_media(&canon);
    // メディア一覧のサムネイルを asset:// で描くための許可 (new_game と同経路)。
    // **編集対象のパッケージはプレイ中のものとは限らない**ので、ここで別途許す。
    let _ = app.asset_protocol_scope().allow_directory(&canon, true);
    let root = canon.display().to_string();
    *editor_root.0.lock().await = Some(canon);
    Ok(EditorOpenView { files, media, from_site, root })
}

/// 編集モードを出る (登録解除)。
#[tauri::command]
pub(crate) async fn close_editor(
    editor_root: tauri::State<'_, EditorRoot>,
    job: tauri::State<'_, BuildJobState>,
) -> Result<(), String> {
    *editor_root.0.lock().await = None;
    if let Some(j) = job.0.lock().await.take() {
        j.discard();
    }
    Ok(())
}

/// 編集ルート内のファイルを読む。
#[tauri::command]
pub(crate) async fn read_editor_file(
    rel_path: String,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<String, String> {
    let guard = editor_root.0.lock().await;
    let Some(base) = guard.as_ref() else { return Err("編集モードではありません".into()) };
    let path = editor::resolve_in_root(base, &rel_path)?;
    std::fs::read_to_string(&path).map_err(|e| format!("読み込みに失敗しました: {e}"))
}

/// 保存の返り。`forked` なら出所メタが消えた (以後は手動配置扱い)。メタ削除だけ失敗したら
/// `forked=false` + 警告 — 保存本体は成功、frontend が from_site を保てば次の保存で再試行。
#[derive(Serialize)]
pub(crate) struct EditorSaveView {
    pub(crate) forked: bool,
    pub(crate) fork_warning: Option<String>,
}

/// 編集ルート内のファイルへ保存する。判定順は spec 28 A.6 で凍結:
/// ①卓ガード → ②パス検証 → ③原子書き込み → ④(fork) 出所メタ削除。
#[tauri::command]
pub(crate) async fn save_package_file(
    rel_path: String,
    text: String,
    fork: bool,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<EditorSaveView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は保存できません".into());
    }
    let guard = editor_root.0.lock().await;
    let Some(base) = guard.as_ref() else { return Err("編集モードではありません".into()) };
    let (forked, fork_warning) =
        editor::save_with_fork(base, &rel_path, &text, fork, update::SOURCE_META_FILES)?;
    Ok(EditorSaveView { forked, fork_warning })
}

/// 層 1 診断 (spec 28 Phase B): 単一ファイルで完結する検査。純テキストなので
/// 編集ルート不要 (CodeMirror の linter がデバウンスして呼ぶ)。
#[tauri::command]
pub(crate) async fn lint_editor_text(
    kind: String,
    text: String,
) -> Result<Vec<editor_lint::EditorDiagnostic>, String> {
    editor_lint::lint_text(&kind, &text)
}

/// 層 2 診断 (spec 28 Phase B): パッケージ全体の `inspect_package` + ファイル帰属。
/// ファイル横断の破れ (幻フラグ・死んだ参照・cast 不整合) はここでしか出ない。
#[tauri::command]
pub(crate) async fn inspect_editor_package(
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<Vec<editor_lint::EditorIssue>, String> {
    let root = {
        let guard = editor_root.0.lock().await;
        guard.clone().ok_or_else(|| "編集モードではありません".to_string())?
    };
    // 帰属は harness (spec 38 のステージングと同じ関数)。
    Ok(editor_lint::inspect_issues(&root))
}

/// 新規キャラクター作成の返り (spec 28 Phase D)。files は更新後の一覧
/// (1 往復で UI が揃う — ref_stock の変更系と同じ流儀)。
#[derive(Serialize)]
pub(crate) struct EditorCreateView {
    pub(crate) rel_path: String,
    pub(crate) files: Vec<editor::EditorFileEntry>,
    pub(crate) forked: bool,
    pub(crate) fork_warning: Option<String>,
}

/// 新規ファイルの雛形を作る (spec 28 Phase D、4 カテゴリ = scenario/character/memoria/
/// campaign)。判定順は保存と同じ: ①卓ガード → ②stem 検証 → ③原子書き込み → ④fork。
#[tauri::command]
pub(crate) async fn create_editor_file(
    category: String,
    stem: String,
    fork: bool,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<EditorCreateView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は作成できません".into());
    }
    let guard = editor_root.0.lock().await;
    let Some(base) = guard.as_ref() else { return Err("編集モードではありません".into()) };
    let (rel_path, forked, fork_warning) =
        editor::create_file(base, &category, &stem, fork, update::SOURCE_META_FILES)?;
    Ok(EditorCreateView { rel_path, files: editor::list_files(base), forked, fork_warning })
}

/// 新しいパッケージの骨格を作る (2026-09-04 ユーザー要望)。パッケージ一覧の「新規作成」から。
/// セッションにも編集ルートにも触らない (作るだけ。登録と編集モード入場は frontend の流れ)。
#[tauri::command]
pub(crate) fn create_local_package(parent: String, name: String, title: String) -> Result<String, String> {
    let root = editor::create_package(Path::new(parent.trim()), name.trim(), &title)?;
    Ok(root.to_string_lossy().into_owned())
}

/// ファイルの削除 (2026-08-27 に v1 昇格 = ユーザーFB)。package.yaml は editor 層が拒否。
/// 不可逆の確認は frontend の責務 (askConfirm)。返りはリネームと同じ形 (files と media の
/// 両方 — 削除はどちらにも効く経路なので、片方だけ返すと消した側の一覧が古いまま残る)。
#[tauri::command]
pub(crate) async fn delete_editor_file(
    rel_path: String,
    fork: bool,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<EditorListsView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は削除できません".into());
    }
    let guard = editor_root.0.lock().await;
    let Some(base) = guard.as_ref() else { return Err("編集モードではありません".into()) };
    delete_editor_file_view(base, rel_path, fork)
}

/// 削除の実体 (command の卓ガード・編集ルート解決の後)。純関数に切り出してあるのは
/// **返りの形をテストで固定する**ため — 消したファイルが一覧から消えていることは、
/// この返りを frontend がそのまま state に写す以上、ここでしか保証できない。
pub(crate) fn delete_editor_file_view(
    base: &std::path::Path,
    rel_path: String,
    fork: bool,
) -> Result<EditorListsView, String> {
    let (forked, fork_warning) =
        editor::delete_file(base, &rel_path, fork, update::SOURCE_META_FILES)?;
    Ok(EditorListsView {
        rel_path,
        files: editor::list_files(base),
        media: editor::list_media(base),
        rewritten: Vec::new(),
        rewrite_warning: None,
        forked,
        fork_warning,
    })
}

/// ファイル名の変更 (spec 28 追補、2026-08-28 ユーザー要望)。同じフォルダの中だけ。
/// テキストの改名は**参照が追随しない** (壊れることは層 2 の inspect が報告する)。
/// **アセットの改名は参照が追随する** (2026-09-14 ユーザー要望) — アセットは lint の射程外で
/// 切れても誰も報告しないので、YAML の image/icon/bgm/sound 欄を書き換える。改名の後に書くので、
/// 書き換えの失敗は改名を巻き戻さず警告で返す (一覧と実体をずらさない)。
#[tauri::command]
pub(crate) async fn rename_editor_file(
    rel_path: String,
    new_name: String,
    fork: bool,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<EditorListsView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は名前を変えられません".into());
    }
    let guard = editor_root.0.lock().await;
    let Some(base) = guard.as_ref() else { return Err("編集モードではありません".into()) };
    let old_rel = rel_path;
    let rel_path = editor::rename_file(base, &old_rel, &new_name)?;
    let (rewritten, rewrite_warning) = match editor::rewrite_asset_references(base, &old_rel, &rel_path) {
        Ok(files) => (files, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    let (forked, fork_warning) = editor::fork_meta(base, fork, update::SOURCE_META_FILES);
    Ok(EditorListsView {
        rel_path,
        files: editor::list_files(base),
        media: editor::list_media(base),
        rewritten,
        rewrite_warning,
        forked,
        fork_warning,
    })
}

/// リネームと削除の返り。**files と media を両方**返す (対象がどちらかは呼び出し側が
/// 知っているが、返りを分けると frontend に分岐が増える — 1 往復で両方揃える)。
/// 削除がこの形になったのは 2026-09-04 (ユーザー報告): 作成と同じ `files` だけの返りを
/// 使い回していたので、メディアを消しても一覧が古いまま残り「無反応」に見えた。
#[derive(Serialize)]
pub(crate) struct EditorListsView {
    pub(crate) rel_path: String,
    pub(crate) files: Vec<editor::EditorFileEntry>,
    pub(crate) media: Vec<editor::EditorFileEntry>,
    /// アセットの改名で参照を書き換えた YAML (相対パス)。削除では常に空。
    pub(crate) rewritten: Vec<String>,
    /// 参照の書き換えに失敗したとき (改名そのものは済んでいる)。
    pub(crate) rewrite_warning: Option<String>,
    pub(crate) forked: bool,
    pub(crate) fork_warning: Option<String>,
}

/// メディアの投入 (spec 28 追補、2026-08-28)。**raw body** で受ける
/// (`put_reference_bytes` と同じ流儀 — JSON の number[] は数 MB で数百万要素になる)。
/// 名前は `x-name` ヘッダ (落とされた元のファイル名。charset へ潰すのは editor 層)。
/// 行き先 (images/ audios/) は**中身の嗅ぎ分けで決まる** — 申告を信じない。
#[tauri::command]
pub(crate) async fn put_editor_media(
    request: tauri::ipc::Request<'_>,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<EditorMediaView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は追加できません".into());
    }
    let raw_name = request
        .headers()
        .get("x-name")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("asset")
        .to_string();
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("ファイルの本体がありません".into());
    };
    let guard = editor_root.0.lock().await;
    let Some(base) = guard.as_ref() else { return Err("編集モードではありません".into()) };
    let (dir, name) = editor::put_media(base, &raw_name, bytes)?;
    Ok(EditorMediaView { rel_path: format!("{dir}/{name}"), media: editor::list_media(base) })
}

/// クロップの書き戻し (spec 28 追補、2026-08-28)。**既存アセットを上書きする** —
/// 名前が変わると参照している YAML を全部書き直す羽目になるので、意図的に同じ ID を保つ。
/// 不可逆の確認は frontend の責務。
#[tauri::command]
pub(crate) async fn replace_editor_media(
    request: tauri::ipc::Request<'_>,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<EditorMediaView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は編集できません".into());
    }
    let rel = request
        .headers()
        .get("x-rel")
        .and_then(|v| v.to_str().ok())
        .ok_or("対象がありません")?
        .to_string();
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("画像の本体がありません".into());
    };
    let guard = editor_root.0.lock().await;
    let Some(base) = guard.as_ref() else { return Err("編集モードではありません".into()) };
    editor::replace_media(base, &rel, bytes)?;
    Ok(EditorMediaView { rel_path: rel, media: editor::list_media(base) })
}

/// メディア操作の返り (投入・置換とも更新後の一覧込み = 1 往復で UI が揃う)。
#[derive(Serialize)]
pub(crate) struct EditorMediaView {
    pub(crate) rel_path: String,
    pub(crate) media: Vec<editor::EditorFileEntry>,
}

/// 補完語彙 (spec 28 Phase C)。編集モード入場時と保存成功時に frontend が取り直す
/// (id 語彙のソースはディスクの保存済み状態 — 未保存バッファの id は次の保存まで出ない)。
#[tauri::command]
pub(crate) async fn editor_vocabulary(
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<editor_vocab::EditorVocabulary, String> {
    let root = {
        let guard = editor_root.0.lock().await;
        guard.clone().ok_or_else(|| "編集モードではありません".to_string())?
    };
    Ok(editor_vocab::build_vocabulary(&root))
}

#[cfg(test)]
mod tests {
    /// 【削除の返りは files と media の両方 (2026-09-04 ユーザー報告)】メディアの削除ボタンを
    /// 押しても一覧が変わらず「無反応」に見えた。真因は返りの形 — 削除は作成と同じ
    /// `files` だけの返りを使い回しており、frontend は返りをそのまま state に写すので
    /// `media` 側の一覧が古いまま残った (リネームは両方返していたので差が出た)。
    /// 削除は YAML にもメディアにも効く経路なので、返りは常に両方揃える。
    #[test]
    fn delete_view_reflects_removal_in_both_files_and_media() {
        use super::delete_editor_file_view;
        let dir = std::env::temp_dir().join(format!("lorekeel_editor_delview_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("scenarios")).unwrap();
        std::fs::create_dir_all(dir.join("images")).unwrap();
        std::fs::write(dir.join("package.yaml"), "title: t
").unwrap();
        std::fs::write(dir.join("scenarios/a.yaml"), "title: a
").unwrap();
        std::fs::write(dir.join("images/a.png"), b"PNGx").unwrap();
        std::fs::write(dir.join("images/b.png"), b"PNGx").unwrap();

        // メディアを消す → 返りの media から消え、files は無傷で載っている。
        let v = serde_json::to_value(delete_editor_file_view(&dir, "images/a.png".into(), false).unwrap()).unwrap();
        let media: Vec<&str> = v["media"].as_array().expect("削除の返りに media が無い")
            .iter().map(|e| e["rel_path"].as_str().unwrap()).collect();
        assert_eq!(media, vec!["images/b.png"], "消したメディアが一覧に残っている");
        let files: Vec<&str> = v["files"].as_array().unwrap().iter().map(|e| e["rel_path"].as_str().unwrap()).collect();
        assert_eq!(files, vec!["package.yaml", "scenarios/a.yaml"]);

        // YAML を消す → files から消え、media も同じ往復で載っている。
        let v = serde_json::to_value(delete_editor_file_view(&dir, "scenarios/a.yaml".into(), false).unwrap()).unwrap();
        let files: Vec<&str> = v["files"].as_array().unwrap().iter().map(|e| e["rel_path"].as_str().unwrap()).collect();
        assert_eq!(files, vec!["package.yaml"]);
        assert_eq!(v["media"].as_array().map(|a| a.len()), Some(1));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
