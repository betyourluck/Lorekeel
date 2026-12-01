//! AI でパッケージを組む (spec 38 Phase C) — 計画 / 組み立て / 適用 / 費用の上限。

use std::path::PathBuf;

use serde::Serialize;
use tauri::Manager;
use tokio::sync::Mutex;

use crate::{build_job, edit_assist, editor, editor_vocab, update};
use crate::commands::editor::{editor_client, table_is_active, EditorRoot};
use crate::commands::files::default_log_dir;
use crate::session::SharedSession;

/// 組み立て (計画と実行) の取り消しフラグ。AI 編集のフラグとは別 (片方を止めて他方を止めない)。
/// newtype なのは EditorRoot と同じ理由 (#89)。
pub(crate) struct BuildCancel(pub(crate) std::sync::atomic::AtomicBool);

/// 実行から適用までの変更セット (一度に 1 つ)。
pub(crate) struct BuildJobState(pub(crate) Mutex<Option<build_job::BuildJob>>);

/// 費用の確認の答えを待つ受け口 (spec 38「費用の上限」、一度に 1 つ)。
pub(crate) struct BuildBudgetReply(pub(crate) build_job::BudgetReplySlot);

/// 計画と組み立ては一度に 1 つ (どちらも LLM を回し、組み立ては一時フォルダを作る)。
pub(crate) static BUILDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 組み立て中フラグの RAII ガード (どの return でも必ず降りる — UpdateGuard と同型)。
pub(crate) struct BuildGuard;
impl BuildGuard {
    pub(crate) fn acquire() -> Result<Self, String> {
        BUILDING
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .map(|_| BuildGuard)
            .map_err(|_| "別の組み立てが進行中です".to_string())
    }
}
impl Drop for BuildGuard {
    fn drop(&mut self) {
        BUILDING.store(false, std::sync::atomic::Ordering::Release);
    }
}

/// 組み立ての共通の入口検査: 卓の最中でない・依頼が空でない・編集モードである。返りは編集ルート。
pub(crate) async fn build_preflight(
    session: &SharedSession,
    editor_root: &EditorRoot,
    request: &str,
) -> Result<PathBuf, String> {
    if table_is_active(session).await {
        return Err("卓の最中は組み立てられません".into());
    }
    if request.trim().is_empty() {
        return Err("依頼が空です".into());
    }
    editor_root.0.lock().await.clone().ok_or_else(|| "編集モードではありません".to_string())
}

/// 組み立ての記録を `app_data/logs/build.jsonl` へ 1 行追記する (2026-11-24)。置き場は `usage.jsonl`
/// と同じく固定 (会話ログの保存先設定には従わせない)。失敗は組み立てを止めない。
pub(crate) fn write_build_log(app: &tauri::AppHandle, entry: &build_job::BuildLog) {
    let Some(path) = default_log_dir(app).map(|d| d.join("build.jsonl")) else {
        return;
    };
    if let Err(e) = build_job::append_build_log(&path, entry) {
        eprintln!("[build] build.jsonl の追記に失敗: {e}");
    }
}

/// `build_plan` の返り。`rejected` は最初の計画が受け付けられなかった理由 (立て直して通った
/// ときだけ中身がある — 画面で「立て直しました」を言う材料)。
#[derive(Serialize)]
pub(crate) struct BuildPlanView {
    pub(crate) items: Vec<harness::package_build::PlanItem>,
    pub(crate) rejected: Vec<String>,
    pub(crate) model: String,
}

/// 計画を立てる (spec 38 決定 2・3)。ディスクには触れない — 計画は作者が画面で直してから
/// `build_run` に渡す。一覧と id 表は今の編集ルートから。
#[tauri::command]
pub(crate) async fn build_plan(
    app: tauri::AppHandle,
    request: String,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<BuildPlanView, String> {
    let root = build_preflight(&session, &editor_root, &request).await?;
    let _guard = BuildGuard::acquire()?;
    let existing: Vec<String> = editor::list_files(&root).into_iter().map(|e| e.rel_path).collect();
    let ids = edit_assist::ids_table(&editor_vocab::build_vocabulary(&root));
    let (client, model) = editor_client(&app)?;
    let t0 = std::time::Instant::now();
    let result = harness::package_build::make_plan(&client, &request, &existing, &ids).await;
    let (items, rejected, error) = match &result {
        Ok(p) => (p.items.clone(), p.rejected.clone(), None),
        Err(e) => (vec![], vec![], Some(e.to_string())),
    };
    write_build_log(
        &app,
        &build_job::BuildLog::Plan {
            root: root.display().to_string(),
            model_id: model.clone(),
            request: request.clone(),
            items,
            rejected,
            strict: client.strict_active(),
            usage: client.usage_ledger(),
            elapsed_ms: t0.elapsed().as_millis() as u64,
            error,
        },
    );
    let planned = result.map_err(|e| e.to_string())?;
    Ok(BuildPlanView { items: planned.items, rejected: planned.rejected, model })
}

/// 組み立てる (spec 38 決定 4〜8・12)。計画 (作者が直したもの) は harness が検め直す。
/// 一時フォルダは `app_data/build_staging/run_*` に作り、結果は変更セットとして持つ — **ディスク
/// には書かない** (書くのは `build_apply`)。進行は `edit-build-progress` イベント (1 行ずつ、
/// ファイルの切り替わりは `▶ path (新規|変更)`)。前の変更セットはここで捨てる (一度に 1 つ)。
///
/// 費用の上限 (spec 38「費用の上限」): 累計 (入力 + 出力) が `budget` の幅に届くたびに
/// `edit-build-budget` イベント (`BudgetReached`) を出し、`build_budget_reply` の答えを待つ。
/// `budget` = 0 は既定 ([`harness::package_build::DEFAULT_BUILD_BUDGET`])。
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn build_run(
    app: tauri::AppHandle,
    request: String,
    plan: Vec<harness::package_build::PlanItem>,
    budget: u64,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
    job: tauri::State<'_, BuildJobState>,
    cancel: tauri::State<'_, BuildCancel>,
    reply: tauri::State<'_, BuildBudgetReply>,
) -> Result<build_job::BuildView, String> {
    use tauri::Emitter;
    let root = build_preflight(&session, &editor_root, &request).await?;
    let _guard = BuildGuard::acquire()?;
    if let Some(prev) = job.0.lock().await.take() {
        prev.discard();
    }
    let (client, model) = editor_client(&app)?;
    let app_data = app.path().app_data_dir().map_err(|e| format!("アプリのデータフォルダが見つかりません: {e}"))?;
    let base = build_job::staging_base(&app_data);
    build_job::clean_leftovers(&base, &root);
    let staging = harness::package_build::Staging::prepare(&root, &build_job::new_staging_dir(&base))?;
    cancel.0.store(false, std::sync::atomic::Ordering::Relaxed);
    let mut progress = |line: String| {
        let _ = app.emit("edit-build-progress", line);
    };
    let step = if budget == 0 { harness::package_build::DEFAULT_BUILD_BUDGET } else { budget };
    let gate = harness::package_build::TokenBudget::new(
        step,
        build_job::SlotAsk {
            slot: &reply.0,
            cancel: &cancel.0,
            announce: |at| {
                let _ = app.emit("edit-build-budget", at);
            },
        },
    );
    let t0 = std::time::Instant::now();
    let result =
        harness::package_build::run_build(&client, &request, &plan, &staging, &cancel.0, &gate, &mut progress).await;
    let head = || build_job::LogHead {
        root: root.display().to_string(),
        model_id: model.clone(),
        request: request.clone(),
    };
    let elapsed_ms = t0.elapsed().as_millis() as u64;
    let outcome = match result {
        Ok(o) => o,
        Err(errs) => {
            let msg = format!("計画を受け付けられませんでした:\n{}", errs.join("\n"));
            write_build_log(
                &app,
                &build_job::run_log(
                    head(),
                    &plan,
                    None,
                    client.usage_ledger(),
                    build_job::BudgetLog::of(&gate),
                    elapsed_ms,
                    Some(msg.clone()),
                ),
            );
            staging.discard();
            return Err(msg);
        }
    };
    // 実行中に編集モードを出た・別のパッケージへ移った: 結果の行き先が無いので捨てる
    // (frontend は実行中に編集モードを出させない — これは二層目)。トークンは使っているので記録は残す。
    let left = (editor_root.0.lock().await.as_deref() != Some(root.as_path()))
        .then(|| "組み立ての途中で編集モードを出たので、結果は捨てました".to_string());
    write_build_log(
        &app,
        &build_job::run_log(
            head(),
            &plan,
            Some(&outcome),
            client.usage_ledger(),
            build_job::BudgetLog::of(&gate),
            elapsed_ms,
            left.clone(),
        ),
    );
    if let Some(msg) = left {
        staging.discard();
        return Err(msg);
    }
    let view = build_job::view_of(&outcome, &model);
    *job.0.lock().await = Some(build_job::BuildJob::new(root, staging, outcome.files));
    Ok(view)
}

/// `build_apply` の返り。`files` は書いた後のファイル一覧 (新規が増える — 1 往復で UI が揃う)。
#[derive(Serialize)]
pub(crate) struct BuildApplyView {
    #[serde(flatten)]
    pub(crate) report: harness::package_build::ApplyReport,
    pub(crate) files: Vec<editor::EditorFileEntry>,
}

/// 変更セットのうち `paths` をディスクへ書く (spec 38 決定 9・10)。実行中にディスクの本文が
/// 変わったファイルは書かない (`conflicts`)。書庫版なら `fork` で出所メタを消す (確認は frontend)。
/// 変更セットはここで終わる (一時フォルダも消える)。組み立てた時と別のパッケージを編集中なら
/// 書かず、変更セットは残す。
#[tauri::command]
pub(crate) async fn build_apply(
    app: tauri::AppHandle,
    paths: Vec<String>,
    fork: bool,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
    job: tauri::State<'_, BuildJobState>,
) -> Result<BuildApplyView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は適用できません".into());
    }
    // 編集ルートの lock を書き終えるまで持つ (保存と同じ — 書いている間に編集ルートが替わらない)。
    let root_guard = editor_root.0.lock().await;
    let mut slot = job.0.lock().await;
    let Some(j) = slot.as_ref() else {
        return Err("適用できる変更セットがありません".into());
    };
    j.check_root(root_guard.as_deref())?;
    let j = slot.take().expect("直前に在ることを確かめた");
    drop(slot);
    let root = j.root().to_path_buf();
    let report = j.apply(&paths, fork, update::SOURCE_META_FILES);
    write_build_log(
        &app,
        &build_job::BuildLog::Apply {
            root: root.display().to_string(),
            written: report.written.clone(),
            conflicts: report.conflicts.clone(),
            errors: report.errors.clone(),
            forked: report.forked,
        },
    );
    Ok(BuildApplyView { report, files: editor::list_files(&root) })
}

/// 変更セットを適用せずに捨てる (一時フォルダも消す)。無ければ何もしない。
#[tauri::command]
pub(crate) async fn build_discard(job: tauri::State<'_, BuildJobState>) -> Result<(), String> {
    if let Some(j) = job.0.lock().await.take() {
        j.discard();
    }
    Ok(())
}

/// 組み立ての取り消し (ファイル境界と周回境界で効く。飛行中の 1 呼び出しは完走)。
/// 止めても書き終えたファイルは変更セットに残る。計画 (1 往復) は取り消せない。
/// 費用の確認を待っている最中なら、その待ちに「止める」を返す (取り消しを立ててから返す順が要 —
/// [`build_job::SlotAsk`])。
#[tauri::command]
pub(crate) async fn build_cancel(
    cancel: tauri::State<'_, BuildCancel>,
    reply: tauri::State<'_, BuildBudgetReply>,
) -> Result<(), String> {
    cancel.0.store(true, std::sync::atomic::Ordering::Relaxed);
    reply.0.reply(false);
    Ok(())
}

/// 費用の確認への答え (spec 38「費用の上限」)。`proceed` = 続ける。待っている確認が無ければ何もしない
/// (組み立てが既に終わった・取り消しで答えが済んだ)。
#[tauri::command]
pub(crate) async fn build_budget_reply(proceed: bool, reply: tauri::State<'_, BuildBudgetReply>) -> Result<(), String> {
    reply.0.reply(proceed);
    Ok(())
}

#[cfg(test)]
mod tests {
    /// 【費用の上限の配線 (spec 38「費用の上限」、2026-12-01)】
    /// - `build_cancel` は待っている費用の確認にも「止める」を返す (返さないと、確認を待ったまま組み立てが
    ///   止まらず `BuildGuard` も降りない)。順は取り消しを立ててから返す (`SlotAsk` が待ちを開いてから
    ///   取り消しを見るのと対 — 逆だと、知らせの直前に押された取り消しを取りこぼす)
    /// - `build_run` は関門つきで組み立て、記録に上限を残す
    ///
    /// State と AppHandle はテストで組めないので、ここは形の表明 (受け口の振る舞いは build_job の PoC)。
    #[test]
    fn build_cancel_answers_a_waiting_budget_question_and_build_run_is_gated() {
        let src = include_str!("build.rs");
        let lib = include_str!("../lib.rs");
        // 本体は列 0 の閉じ括弧まで (行で切る — 作業ツリーの改行が CRLF でも同じに切れる)。
        let body_of = |head: &str| -> String {
            let start = src.find(head).unwrap_or_else(|| panic!("{head} がある"));
            src[start..].lines().take_while(|l| *l != "}").collect::<Vec<_>>().join("\n")
        };
        let cancel = body_of("async fn build_cancel(");
        let store = cancel.find("cancel.0.store(true").expect("取り消しを立てる");
        let reply = cancel.find("reply.0.reply(false)").expect("待っている確認に「止める」を返す");
        assert!(store < reply, "取り消しを立ててから返す");
        let run = body_of("async fn build_run(");
        assert!(run.contains("TokenBudget::new("), "build_run は費用の上限を作る");
        assert!(run.contains("&cancel.0, &gate,"), "run_build に関門を渡す (Unmetered にしない)");
        assert!(run.matches("BudgetLog::of(&gate)").count() == 2, "記録の 2 経路とも上限を残す");
        // 受け口の状態と答えの command が登録されている (無いと実行時にだけ落ちる)。
        assert!(lib.contains(".manage(BuildBudgetReply("), "受け口を manage する");
        let handler = &lib[lib.find("generate_handler![").expect("command の表")..];
        let handler = &handler[..handler.find("])").expect("表の終わり")];
        assert!(handler.contains("build_budget_reply,"), "build_budget_reply を登録する");
    }
}
