//! セーブ (spec 07) — autosave・手動スロット・シードのリセット。

use std::path::{Path, PathBuf};

use harness::{load_session, save_session};
use serde::Serialize;
use tauri::Manager;

use crate::{normalize_path, repo_root};
use crate::commands::game::{restore_session, session_save_of};
use crate::session::{GameSession, SharedSession};
use crate::views::{normalize, GameView};

/// 手動セーブスロットの本数 (spec 07 Phase D)。スロット番号は 1..=SAVE_SLOTS。
pub(crate) const SAVE_SLOTS: u8 = 5;

/// パッケージ dir の安定キー (FNV-1a 64bit hex)。オートセーブ/スロットのファイル名 stem。
/// 依存ゼロ・プロセス/バージョン非依存の安定ハッシュ。
pub(crate) fn package_save_stem(pkg_dir: &Path) -> String {
    let key = pkg_dir.to_string_lossy();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// セーブのファイル名 (拡張子込み)。`slot=None` はオートセーブ、`Some(n)` は手動スロット n。
/// 純関数 = PoC でスロット同士・オートセーブとの非衝突を固定する。
pub(crate) fn save_file_name(stem: &str, slot: Option<u8>) -> String {
    match slot {
        None => format!("{stem}.yaml"),
        Some(n) => format!("{stem}_slot{n}.yaml"),
    }
}

/// セーブの置き場 (`app_data_dir/saves`)。app data dir = OS 標準のアプリデータ置き場 —
/// 配布 zip を差し替えてもセーブが消えない (パッケージフォルダを汚さない)。
pub(crate) fn saves_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("saves"))
}

/// 参照ストックの置き場 (spec 27): `app_data_dir/refs/<パッケージパスの FNV>`。
/// FNV は `package_save_stem` と**同じ関数**で求める (入力はパッケージパスのみ・スロット番号は
/// `save_file_name` が別途付与する) = 粒度は**パッケージ単位**。プレイスルー単位にすると
/// ロードのたびに育てた参照が巻き戻る (決定 2)。
pub(crate) fn refs_root(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("refs"))
}

pub(crate) fn refs_dir(app: &tauri::AppHandle, pkg_dir: &Path) -> Option<PathBuf> {
    Some(refs_root(app)?.join(package_save_stem(pkg_dir)))
}

/// パッケージ別オートセーブのパス (spec 07 Phase C): `saves/<パスのFNVハッシュ>.yaml`。
/// パッケージ別 1 autosave (最新進捗)。
pub(crate) fn autosave_path(app: &tauri::AppHandle, pkg_dir: &Path) -> Option<PathBuf> {
    Some(saves_dir(app)?.join(save_file_name(&package_save_stem(pkg_dir), None)))
}

/// 手動セーブスロットのパス (spec 07 Phase D): `saves/<ハッシュ>_slot{n}.yaml`。
/// autosave と同じ器 (SessionSave) を別名で書くだけ — 「気に入ったシーン」の凍結点。
pub(crate) fn slot_save_path(app: &tauri::AppHandle, pkg_dir: &Path, slot: u8) -> Option<PathBuf> {
    Some(saves_dir(app)?.join(save_file_name(&package_save_stem(pkg_dir), Some(slot))))
}

/// package_path (repo 相対 or 絶対) を正規化済み絶対パスへ解決する
/// (セーブのハッシュ・パッケージロードの起点。`..` は asset protocol が拒否するので畳む)。
pub(crate) fn resolve_pkg_dir(rel: &str) -> PathBuf {
    let p = Path::new(rel);
    let dir = if p.is_absolute() { PathBuf::from(rel) } else { repo_root().join(rel) };
    normalize_path(&dir)
}

/// 手動セーブスロット一覧の 1 項目 (スロットダイアログ表示用、spec 07 Phase D)。
#[derive(Serialize)]
pub(crate) struct SlotView {
    /// スロット番号 (1..=SAVE_SLOTS)。
    pub(crate) slot: u8,
    /// セーブが存在するか (false なら空きスロット、以下のメタは零値)。
    pub(crate) exists: bool,
    /// セーブ時点のターン数。
    pub(crate) turn: u32,
    /// 保存日時 (file mtime, epoch ms)。frontend が locale 表示する。取れなければ None。
    pub(crate) saved_at_ms: Option<u64>,
    /// 直前の語りの冒頭 (シーン識別の手がかり。「気に入ったシーン」を探す目印)。
    pub(crate) snippet: String,
}

/// 語りの冒頭をスロット一覧用に整形する (60 字 + …。改行は空白へ、char 境界安全)。
pub(crate) fn narration_snippet(s: &str) -> String {
    let t = normalize(s).replace('\n', " ");
    let t = t.trim();
    let mut out: String = t.chars().take(60).collect();
    if t.chars().count() > 60 {
        out.push('…');
    }
    out
}

/// スロット 1 本の view を作る。読めない/版不一致は「空き」扱い (寛容 — autosave_turn と同基準)。
pub(crate) fn slot_view(app: &tauri::AppHandle, pkg_dir: &Path, slot: u8) -> SlotView {
    let path = slot_save_path(app, pkg_dir, slot);
    let loaded = path.as_deref().and_then(|p| load_session(p).ok());
    match loaded {
        Some(save) => SlotView {
            slot,
            exists: true,
            turn: save.state.turn,
            saved_at_ms: path
                .as_deref()
                .and_then(|p| std::fs::metadata(p).ok())
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64),
            snippet: narration_snippet(&save.last_narration),
        },
        None => SlotView { slot, exists: false, turn: 0, saved_at_ms: None, snippet: String::new() },
    }
}

/// パッケージのセーブ (autosave + 手動スロット全部) を削除する (一覧から外す時の孤児掃除)。
/// セーブは `app_data/saves/` のファイルなので、localStorage の一覧からパスを消すだけでは
/// 残り続けて溜まる。frontend が削除確認の上で呼ぶ。
/// 1 つでも削除したら true、元々無ければ false (どちらも成功)。
#[tauri::command]
pub(crate) fn delete_autosave(app: tauri::AppHandle, package_path: String) -> Result<bool, String> {
    let dir = resolve_pkg_dir(&package_path);
    let mut targets: Vec<PathBuf> = Vec::new();
    targets.push(autosave_path(&app, &dir).ok_or("アプリデータフォルダを解決できない")?);
    for n in 1..=SAVE_SLOTS {
        if let Some(p) = slot_save_path(&app, &dir, n) {
            targets.push(p);
        }
    }
    let mut removed = false;
    for p in targets {
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| format!("セーブの削除に失敗: {e}"))?;
            removed = true;
        }
    }
    Ok(removed)
}

/// 受理ターン・決断・対決ラウンド・既成事実編集の後の autosave (5 経路の唯一の実体)。
/// 失敗しても進行は止めない (セーブは救済機構でセッション本体を殺さない) が、**黙らない** —
/// eprintln はリリースビルドで見えないので `autosave-failed` イベントでトーストへ
/// (failures #98 の棚卸し、2026-09-06)。黙ると「進めたつもりの進行が次回起動で消える」=
/// spec 07 が守るはずのものを静かに失う形になる。失敗は受理ターンごとに高々 1 回鳴るので、
/// トーストの再表示が「まだ失敗している」の合図を兼ねる (`synopsis-failed` と同じ流儀)。
pub(crate) fn autosave(app: &tauri::AppHandle, sess: &GameSession) {
    use tauri::Emitter;
    let Some(path) = sess.save_path.as_ref() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = save_session(path, &session_save_of(sess)) {
        let msg = e.to_string();
        eprintln!("[警告] オートセーブ失敗: {msg}");
        let _ = app.emit("autosave-failed", msg);
    }
}

/// **ダイスの seed を振り直す** (プレイヤーの meta 操作)。
///
/// 決定論の裏返しで、セーブ地点からやり直しても出目が同じになり別の筋を見られない。
/// その逃げ道で、save/load と同じ層にある — LLM の op にも authored トリガーにも経路が無い。
///
/// **ここでは保存しない**。次に保存される時 (受理ターンの autosave / 手動スロット) に
/// 新しい seed が書かれる。押しただけで既存のセーブを塗り替えないための線引き
/// (押した直後にやめれば、セーブは元の seed のまま残る)。
#[tauri::command]
pub(crate) async fn reset_seed(session: tauri::State<'_, SharedSession>) -> Result<u64, String> {
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが開始されていません")?;
    // OS 時刻のナノ秒を種にする (gm_core は純粋なので乱数源を持たない = 上位の責務)。
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        // 同一ナノ秒で二度押しても同じ種にならないよう、現在の seed を混ぜる。
        ^ sess.state.rng.seed.rotate_left(17);
    sess.state.reseed(seed);
    Ok(seed)
}

// =============================================================================
// 手動セーブスロット (spec 07 Phase D) — 「気に入ったシーンから何度でもやり直す」
// =============================================================================

/// 手動セーブスロットの一覧 (5 本、空きも含む)。
/// `package_path` 省略時は**プレイ中 session のパッケージ** (セーブモード = 保存先の真実は
/// session が握る — ヘッダーの選択を後から変えても保存先はプレイ中のゲーム)。
/// 指定時はそのパッケージ (ロードモード = ヘッダーで選択中のパッケージ、「続きから」と同じ意味論)。
#[tauri::command]
pub(crate) async fn list_save_slots(
    app: tauri::AppHandle,
    package_path: Option<String>,
    session: tauri::State<'_, SharedSession>,
) -> Result<Vec<SlotView>, String> {
    let pkg_dir = match package_path {
        Some(p) => resolve_pkg_dir(&p),
        None => session
            .lock()
            .await
            .as_ref()
            .map(|s| s.package_root.clone())
            .ok_or("ゲームが開始されていません")?,
    };
    Ok((1..=SAVE_SLOTS).map(|n| slot_view(&app, &pkg_dir, n)).collect())
}

/// 現在のプレイ状態を手動スロットへ保存する。autosave と同じ器 (SessionSave) をスロット名で
/// 書くだけ — autosave が「最新進捗」、スロットは「気に入ったシーンの凍結点」(ロードしても
/// 上書きされないので、同じ場面を何度でもロールプレイし直せる)。
#[tauri::command]
pub(crate) async fn save_slot(
    app: tauri::AppHandle,
    slot: u8,
    session: tauri::State<'_, SharedSession>,
) -> Result<SlotView, String> {
    if !(1..=SAVE_SLOTS).contains(&slot) {
        return Err(format!("スロットは 1〜{SAVE_SLOTS} です"));
    }
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let path = slot_save_path(&app, &sess.package_root, slot)
        .ok_or("アプリデータフォルダを解決できない")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("セーブフォルダの作成に失敗: {e}"))?;
    }
    let save = session_save_of(sess);
    let pkg_root = sess.package_root.clone();
    drop(guard);
    save_session(&path, &save).map_err(|e| e.to_string())?;
    Ok(slot_view(&app, &pkg_root, slot))
}

/// 手動スロットから再開する。実体は [`restore_session`] (resume_game と同経路) —
/// `GameSession` を丸ごと差し替えるので、プレイ中でも前のプレイは忘れられ、GM は次ターンから
/// ロードされた state/chronicle/あらすじだけを読み直す (LLM に持続会話は無い)。
/// ロード時に autosave は書かない (「眺めるだけロード」が最新進捗を壊さない —
/// autosave が動くのはロード後の最初の受理ターンから)。
#[tauri::command]
pub(crate) async fn load_slot(
    app: tauri::AppHandle,
    package_path: String,
    slot: u8,
    lang: Option<String>,
    session: tauri::State<'_, SharedSession>,
) -> Result<GameView, String> {
    if !(1..=SAVE_SLOTS).contains(&slot) {
        return Err(format!("スロットは 1〜{SAVE_SLOTS} です"));
    }
    let path = slot_save_path(&app, &resolve_pkg_dir(&package_path), slot)
        .ok_or("アプリデータフォルダを解決できない")?;
    restore_session(&app, package_path, &path, lang, session.inner()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 【セーブスロット PoC (2026-07-16, spec 07 Phase D)】ファイル名は安定で、
    /// 5 スロットは互いに・オートセーブとも衝突しない (同フォルダ同居の前提)。
    #[test]
    fn save_file_names_are_stable_and_slots_distinct_from_autosave() {
        use super::{package_save_stem, save_file_name, SAVE_SLOTS};
        let stem = package_save_stem(Path::new(r"D:\pkgs\houkago"));
        assert_eq!(
            stem,
            package_save_stem(Path::new(r"D:\pkgs\houkago")),
            "同一パスは常に同じ stem (プロセス/バージョン非依存)"
        );
        assert_ne!(
            stem,
            package_save_stem(Path::new(r"D:\pkgs\escape")),
            "別パッケージは別 stem"
        );
        let auto = save_file_name(&stem, None);
        let slots: Vec<String> =
            (1..=SAVE_SLOTS).map(|n| save_file_name(&stem, Some(n))).collect();
        assert!(!slots.contains(&auto), "スロットはオートセーブと衝突しない");
        let uniq: std::collections::BTreeSet<&String> = slots.iter().collect();
        assert_eq!(uniq.len(), slots.len(), "{SAVE_SLOTS} スロットは互いに別ファイル");
        assert!(auto.ends_with(".yaml") && slots.iter().all(|s| s.ends_with(".yaml")));
    }

    /// 【セーブスロット PoC】一覧の語り冒頭 (snippet) は 60 字で切り (char 境界安全 =
    /// 日本語で panic しない)、literal `\n` も実改行も空白へ畳む (1 行表示)。
    #[test]
    fn narration_snippet_truncates_at_char_boundary_and_flattens_newlines() {
        use super::narration_snippet;
        let long = "あ".repeat(100);
        let s = narration_snippet(&long);
        assert_eq!(s.chars().count(), 61, "60 字 + …");
        assert!(s.ends_with('…'));
        assert_eq!(narration_snippet("一行目\\n二行目"), "一行目 二行目", "literal \\n は空白へ");
        assert_eq!(narration_snippet("一行目\n二行目"), "一行目 二行目", "実改行も空白へ");
        assert_eq!(narration_snippet("短い"), "短い", "短文はそのまま (… なし)");
    }
}
