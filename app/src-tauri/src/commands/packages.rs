//! ローカルのパッケージ一覧。

use harness::{load_session, read_manifest};
use serde::Serialize;
use tauri::Manager;

use crate::commands::saves::{autosave_path, resolve_pkg_dir, slot_save_path, SAVE_SLOTS};
use crate::commands::site::UPDATING;
use crate::update;

/// パッケージ一覧の1項目 (GUI のフォルダ一覧表示用)。frontend が localStorage に持つパスごとに作る。
#[derive(Serialize)]
pub(crate) struct PackageEntry {
    /// localStorage が保持するパス (repo root 相対 or 絶対)。
    pub(crate) path: String,
    pub(crate) title: String,
    pub(crate) description: String,
    /// プレイ可能か (manifest が読めれば true。単発・campaign-entry 双方対応)。読込エラー時のみ false。
    pub(crate) playable: bool,
    /// package.yaml が読めない等のエラー (一覧から外さず理由を表示する)。
    pub(crate) error: Option<String>,
    /// オートセーブが在ればその時点のターン数 (「続きから (turn N)」の提示素。無ければ None)。
    pub(crate) autosave_turn: Option<u32>,
    /// 手動セーブスロット (spec 07 Phase D) が 1 つでも在るか (パッケージ削除時の確認に使う)。
    pub(crate) has_slots: bool,
    /// 出所メタ (spec 17) が在れば取得元サイトと書庫 id。サイトタブの「取得済み」判定に使う
    /// (同じ配布物を `_2` で二重取得させない)。手動配置・自作は None = 判定の対象外。
    pub(crate) source_site: Option<String>,
    pub(crate) source_id: Option<String>,
}

/// localStorage 由来のパス列について、各 `package.yaml` の manifest を読み一覧 view を返す。
/// entry は解決しない (一覧は title/description だけ要る、campaign パッケージも一覧には出す)。
#[tauri::command]
pub(crate) async fn list_packages(app: tauri::AppHandle, paths: Vec<String>) -> Vec<PackageEntry> {
    // spec 17 rev2 A-3: 更新スワップのクラッシュ残骸を掃除 (tmp 削除 / .bak 自動復旧)。
    // 書庫取得物の置き場 (app_data/packages) だけを走査する (repo 同梱・手動配置は触らない)。
    // **更新中はしない**: `.update_tmp_*` は残骸と展開中の staging を名前で区別できないので、
    // 更新の最中に一覧を開くと自分の staging を消してしまう (旧は復旧されるが更新が落ちる)。
    if !UPDATING.load(std::sync::atomic::Ordering::Acquire) {
        if let Ok(data_dir) = app.path().app_data_dir() {
            update::cleanup_leftovers(&data_dir.join("packages"));
        }
    }
    paths
        .into_iter()
        .map(|p| {
            let dir = resolve_pkg_dir(&p);
            // オートセーブの有無 (spec 07 Phase C)。読めない/版不一致は「続き無し」扱い (寛容)。
            let autosave_turn = autosave_path(&app, &dir)
                .and_then(|sp| load_session(&sp).ok())
                .map(|s| s.state.turn);
            // 手動スロット (Phase D) の有無 (存在チェックのみ = 5 本 parse しない)。
            let has_slots = (1..=SAVE_SLOTS)
                .any(|n| slot_save_path(&app, &dir, n).is_some_and(|sp| sp.exists()));
            // 出所メタ (spec 17)。無ければ手動配置 = 更新機構も取得済み判定も触らない。
            let meta = update::read_source_meta(&dir);
            let (source_site, source_id) = meta
                .map(|m| (Some(m.site_url), Some(m.id)))
                .unwrap_or((None, None));
            match read_manifest(&dir) {
                Ok(m) => {
                    // 単発シナリオも campaign-entry も playable (new_game が entry を分岐)。
                    let playable = true;
                    PackageEntry {
                        path: p,
                        title: m.title,
                        description: m.description,
                        playable,
                        error: None,
                        autosave_turn,
                        has_slots,
                        source_site,
                        source_id,
                    }
                }
                Err(e) => PackageEntry {
                    path: p.clone(),
                    title: p,
                    description: String::new(),
                    playable: false,
                    error: Some(e.to_string()),
                    autosave_turn: None,
                    has_slots,
                    source_site,
                    source_id,
                },
            }
        })
        .collect()
}
