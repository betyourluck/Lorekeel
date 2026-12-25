//! Kataribe デスクトップ殻のバックエンド (Tauri2)。
//!
//! 役割は **harness のターンループを Tauri command で叩くだけ**。正本 (gm_core) も
//! ナレーター脚 (llm_client) も裁定結線 (harness) も一切変えない。CLI `play` を GUI に
//! 置き換えた「提示経路」であり、状態の真実は終始 backend (GameState) が握る。frontend は
//! 状態を持たず、command が返す view DTO を描画するだけ。
//!
//! command:
//! - `new_game(scenario_path?)`: シナリオ + characters + 伏線をロードし初期 state を作って session に格納
//! - `play_turn(action)`: session を lock し run_turn → 発火 recall を pending_lore に持ち越し → view を返す

mod build_job;
mod edit_assist;
mod editor;
mod editor_lint;
mod editor_vocab;
mod image_gen;
mod image_history;
mod tts;
mod ref_stock;
mod rename;
mod secret_store;
pub use rename::migrate_webview_storage;
mod relay;
mod settings_store;
mod site;
mod update;

mod commands;
mod map_view;
mod session;
mod usage;
mod views;

#[cfg(test)]
mod test_support;

use std::path::{Component, Path, PathBuf};

use gm_core::Lang;
use tauri::Manager;
use tokio::sync::Mutex;

use crate::commands::build::{BuildBudgetReply, BuildCancel, BuildJobState};
use crate::commands::editor::{EditAssistCancel, EditorRoot};
use crate::session::{GuestAssetRoot, SharedSession};
use crate::usage::UsageState;

/// 1 ターンあたりの再生成上限 (CLI `play` と同値)。
const MAX_ATTEMPTS: u32 = 4;
/// 初期 RNG seed を決める。既定は**新しいゲームごとに変える** (時刻由来) — 固定 seed だと
/// 配役 (role_assignment) も出目列も毎回同一になる (実プレイ発見: 主人公が常に占い師)。
/// 再現したい時は `LOREKEEL_SEED=42`。seed は RngState に保存されオートセーブにも残る。
fn resolve_seed() -> u64 {
    if let Some(v) = harness::env_var("SEED") {
        if let Ok(n) = v.trim().parse::<u64>() {
            return n;
        }
    }
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(42)
}
/// 既定パッケージ (リポジトリ root からの相対フォルダ)。
const DEFAULT_PACKAGE: &str = "packages/escape";

// =============================================================================
// helpers
// =============================================================================

/// リポジトリ root (scenarios/ characters/ memoria/ が在る所)。
/// `app/src-tauri` からコンパイル時に解決 (cwd 非依存)。
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

/// LLM 設定 (.env) の永続化先: `app_data_dir/.env`。saves/logs/packages と同じ per-user
/// 書込可能な場所で、**配布 exe でも書ける**。旧 `repo_root()/.env` はビルド時に焼いた開発パス
/// (CARGO_MANIFEST_DIR/../..) で、インストール版では存在せず保存に失敗していた (spec 07 の
/// app_data_dir 移行漏れ)。`set_llm_config` が書き、起動時 setup がここから読む。
fn config_env_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join(".env"))
}

/// 改名 (Kataribe → Lorekeel) の告知材料。**旧インストールが在ったときだけ** `old_dir` が
/// 入る — frontend はそれを見て一度きりの告知を出す (新規ユーザーには何も出さない)。
#[tauri::command]
fn rename_notice(notice: tauri::State<'_, rename::RenameNotice>) -> rename::RenameNotice {
    notice.inner().clone()
}

/// パスを字句的に正規化する (`.`/`..` を畳み、native 区切りに統一)。
/// **Tauri asset protocol は `..` を含むパスを 403 で拒否する** (トラバーサル防止) ため、
/// scope 許可・アセット解決の前に絶対パスを綺麗にしておく (repo_root が `../..` を残すのが原因)。
fn normalize_path(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// 却下理由の表示言語。`LOREKEEL_LANG=en` (旧 `KATARIBE_LANG` も可) で英語、既定は日本語 (CLI と同値)。
fn lang_from_env() -> Lang {
    match harness::env_var("LANG").as_deref() {
        Some("en") | Some("En") | Some("EN") => Lang::En,
        _ => Lang::Ja,
    }
}

pub fn run() {
    tauri::Builder::default()
        .manage(SharedSession::new(None))
        .manage(UsageState::default())
        .manage(GuestAssetRoot::new(None))
        .manage(EditorRoot(Mutex::new(None)))
        .manage(EditAssistCancel(std::sync::atomic::AtomicBool::new(false)))
        .manage(BuildCancel(std::sync::atomic::AtomicBool::new(false)))
        .manage(BuildJobState(Mutex::new(None)))
        .manage(BuildBudgetReply(build_job::BudgetReplySlot::default()))
        .setup(|app| {
            commands::local_llm::setup(app.handle());
            // 前回 set_llm_config が保存した app_data_dir/.env を読み込む (無ければ何もしない)。
            // **override で読む**: dev では main.rs の dotenvy が repo .env を先に読んでおり、
            // 非 override だと GUI で保存した設定が repo .env に毎回隠れる —「再起動すると
            // 別プロバイダに戻る」の真因。GUI の保存値 = ユーザーの最後の明示意思が唯一の真実。
            // (repo .env は CLI play 用。app_data/.env が未保存のキーは従来どおり repo 値が生きる。)
            if let Some(p) = config_env_path(app.handle()) {
                dotenvy::from_path_override(&p).ok();
            }
            // 改名 (Kataribe → Lorekeel) の一度きりの移行。**.env を読む前ではなく後**に
            // 見えると困るので順序に注意 — ここで運んでから読み直す (初回だけ二度読み)。
            if let Ok(dir) = app.path().app_data_dir() {
                let notice = rename::migrate(&dir);
                if notice.migrated {
                    if let Some(p) = config_env_path(app.handle()) {
                        dotenvy::from_path_override(&p).ok();
                    }
                }
                app.manage(notice);
                // spec 34: .env に平文で残っている鍵を資格情報ストアへ移し (読み戻して一致した
                // ものだけ .env から消す)、ストアにある鍵をプロセス env へ載せる。**.env を読んだ後**
                // でなければならない — ストアの値が .env の値 (移行前の平文・dev の repo .env) に勝つ。
                let store = secret_store::KeyringStore::new();
                if let Some(p) = config_env_path(app.handle()) {
                    for w in secret_store::migrate_env_secrets(&store, &p) {
                        eprintln!("[secret_store] {w}");
                    }
                }
                for w in secret_store::load_secrets_into_env(&store, secret_store::SECRET_ENV_KEYS) {
                    eprintln!("[secret_store] {w}");
                }
                // spec 30: 利用量 jsonl の置き場 (固定。会話ログの保存先設定には従わせない)。
                app.state::<UsageState>().set_log_path(dir.join("logs").join("usage.jsonl"));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::game::new_game,
            commands::game::resume_game,
            commands::play::play_turn,
            commands::dice::resolve_dice_decision,
            commands::dice::play_contest_round,
            commands::packages::list_packages,
            commands::saves::list_save_slots,
            commands::saves::reset_seed,
            commands::game::resolve_asset_path,
            commands::saves::save_slot,
            commands::saves::load_slot,
            commands::config::get_llm_config,
            commands::config::get_profile_secrets,
            commands::config::set_profile_secrets,
            commands::config::delete_profile_secrets,
            commands::config::secret_store_status,
            commands::config::delete_all_secrets,
            commands::config::set_llm_config,
            commands::config::get_summary_llm_config,
            commands::config::set_summary_llm_config,
            commands::config::get_editor_llm_config,
            commands::config::set_editor_llm_config,
            commands::config::set_summary_timeout,
            commands::config::get_recent_turns,
            commands::config::set_recent_turns,
            usage::usage_snapshot,
            commands::config::get_dev_mode,
            commands::config::set_dev_mode,
            commands::config::get_jev_config,
            commands::config::set_jev_config,
            commands::config::load_ui_settings,
            commands::config::save_ui_settings,
            rename_notice,
            commands::site::fetch_site_packages,
            usage::fetch_price_table,
            commands::site::install_site_package,
            commands::site::check_package_updates,
            commands::site::package_is_locally_edited,
            commands::site::update_site_package,
            commands::site::fetch_app_update,
            commands::files::open_external_url,
            commands::files::get_default_log_dir,
            commands::files::save_log_file,
            commands::files::open_log_folder,
            commands::local_llm::local_llm_view,
            commands::local_llm::local_llm_download,
            commands::local_llm::local_llm_cancel,
            commands::local_llm::local_llm_dismiss,
            commands::local_llm::local_llm_set_gpu,
            commands::local_llm::local_llm_stop,
            commands::local_llm::local_llm_trash,
            commands::media::get_default_image_dir,
            commands::media::open_image_folder,
            commands::media::get_image_api_keys,
            commands::media::set_image_api_key,
            commands::media::image_gen_probe,
            commands::media::generate_image,
            commands::media::synthesize_speech,
            commands::media::save_generated_image,
            commands::media::list_generated_images,
            commands::media::delete_generated_image,
            commands::media::export_generated_image,
            commands::media::list_settings_sheets,
            commands::media::set_reference_slot,
            commands::media::put_reference_bytes,
            commands::media::put_reference_from_asset,
            commands::media::pick_generated_image,
            commands::media::put_reference_from_path,
            commands::media::delete_reference_slot,
            commands::media::reseed_reference_stock,
            commands::files::open_package_folder,
            commands::files::pick_package_folder,
            commands::editor::open_editor,
            commands::editor::close_editor,
            commands::editor::read_editor_file,
            commands::editor::save_package_file,
            commands::editor::lint_editor_text,
            commands::editor::inspect_editor_package,
            commands::editor::editor_vocabulary,
            commands::editor::edit_assist_run,
            commands::editor::edit_assist_cancel,
            commands::build::build_plan,
            commands::build::build_run,
            commands::build::build_apply,
            commands::build::build_discard,
            commands::build::build_cancel,
            commands::build::build_budget_reply,
            commands::editor::create_editor_file,
            commands::editor::create_local_package,
            commands::editor::delete_editor_file,
            commands::editor::rename_editor_file,
            commands::editor::put_editor_media,
            commands::editor::replace_editor_media,
            commands::saves::delete_autosave,
            commands::game::facts_add,
            commands::game::facts_edit,
            commands::game::facts_delete,
            commands::claims::claims_view,
            commands::claims::claims_retract,
            commands::party::set_participants,
            commands::party::submit_turn_input,
            commands::party::turn_input_status,
            commands::play::play_party_turn,
            commands::party::state_view_for,
            commands::party::reveal_next,
            commands::party::reveal_all,
            commands::game::resume_from_file,
            commands::game::package_content_hash,
            commands::party::current_game_view,
            commands::game::begin_guest_session,
            commands::relay::relay_upload_package,
            commands::relay::relay_fetch_package,
            commands::relay::relay_delete_package
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| {
            // spec 43: 推論サーバー (子プロセス) を残さない。
            if let tauri::RunEvent::Exit = event {
                commands::local_llm::shutdown(app);
            }
        });
}

#[cfg(test)]
mod tests {
    use crate::commands::media::GeneratedImageView;
    use crate::commands::site::{InstalledPackage, UpdateResult};
    use super::*;

    /// 【CSP がノックサーバーへの WebSocket を通すこと (spec 23)】
    ///
    /// **開発ビルドでは CSP が効かない** — `devUrl` の間は画面を Vite が配るので、
    /// Tauri が自分で配る本番だけに CSP が乗る。つまり CSP 由来の破れは
    /// `npm run tauri dev` では絶対に再現せず、**インストールした exe で初めて出る**
    /// (2026-07-23 実測: dev は繋がるがリリースだけ「ノックサーバーに接続できません」)。
    /// 人が dev で気づけない層なので、設定の字面をここで固定する。
    ///
    /// 部屋コードの配送先はユーザーが差し替えられる (契約 `knock_hosting` = 信頼点を
    /// 自前ホストできることが安全装置) ので、単一ホストの allowlist にはできない。
    #[test]
    fn csp_allows_websocket_to_a_user_configurable_knock_server() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json");
        let csp = conf["app"]["security"]["csp"]
            .as_str()
            .expect("csp が宣言されていること");
        let connect = csp
            .split(';')
            .map(str::trim)
            .find(|d| d.starts_with("connect-src"))
            .expect("connect-src ディレクティブ");
        // `default-src` に落ちず connect-src が明示されている以上、ここに無い scheme は
        // 全て遮断される (WebSocket も connect-src の管轄)。
        assert!(
            connect.contains("wss:"),
            "TLS の WebSocket を通さないと公式・自前ホストどちらのノックサーバーにも繋がらない: {connect}"
        );
        assert!(
            connect.contains("ws://localhost:*") && connect.contains("ws://127.0.0.1:*"),
            "手元で knock を立てて試す経路 (平文 ws) も通しておく: {connect}"
        );
    }

    /// 【`..` 畳み】asset protocol が拒否する `..` をパスから除去する (403 の原因対策)。
    #[test]
    fn normalize_path_collapses_parent_dirs() {
        #[cfg(windows)]
        let p = Path::new(r"D:\Github\Kataribe\app\src-tauri\..\..\packages\houkago");
        #[cfg(windows)]
        let want = PathBuf::from(r"D:\Github\Kataribe\packages\houkago");
        #[cfg(not(windows))]
        let p = Path::new("/home/u/proj/app/src-tauri/../../packages/houkago");
        #[cfg(not(windows))]
        let want = PathBuf::from("/home/u/proj/packages/houkago");
        let got = normalize_path(p);
        assert_eq!(got, want, ".. が畳まれ '..' を含まない");
        assert!(!got.to_string_lossy().contains(".."), "結果に '..' が残らない");
    }

    /// 【failures #98 — 沈黙する失敗の配線】backend が `app.emit("...")` で出すゲーム
    /// イベントは、frontend の `GAME_EVENTS` (transport.ts の中継表) に**全部**載っていなければ
    /// ならない。載っていない名前は `LocalTransport.onEvent` が購読せず、ホストがゲストへ
    /// 中継もしないので、emit しても**誰にも届かず**エラーも出ない — `epilogue-failed` を
    /// 足すとき frontend を忘れると、この Red で分かる。名前の一覧は両ファイルの本文から
    /// 機械抽出する (手で写した一覧は写し漏れの側に穴を開ける)。
    #[test]
    fn every_emitted_game_event_is_forwarded_by_the_frontend_transport() {
        let transport = include_str!("../../src/transport.ts");
        // 走査は src/ 配下の全 .rs (emit は command のファイルごとに散っている。ファイルを
        // 手で列挙すると、足したファイルが走査から漏れる)。
        fn sources(dir: &Path, out: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).expect("src を読める") {
                let path = entry.expect("dir entry").path();
                if path.is_dir() {
                    sources(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(std::fs::read_to_string(&path).expect("ソースを読める"));
                }
            }
        }
        let mut backend = Vec::new();
        sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut backend);
        assert!(backend.len() > 10, "src の .rs を拾えていない: {}", backend.len());
        let mut emitted: Vec<&str> = backend
            .iter()
            .flat_map(|src| src.match_indices(".emit(\"").map(move |(i, m)| (src, i + m.len())))
            .map(|(src, at)| {
                let rest = &src[at..];
                &rest[..rest.find('"').expect("閉じ引用符")]
            })
            // イベント名の形 (英小文字とハイフン) だけ残す — このテスト自身の doc comment の
            // `.emit("...")` のような説明用の書き方を拾わない (本文は自分自身を include する)。
            .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
            .collect();
        emitted.sort_unstable();
        emitted.dedup();
        // 抽出器が実物を捉えていることの自己検査 (0 件で緑になる形を許さない)。
        assert!(emitted.contains(&"synopsis-failed"), "抽出できていない: {emitted:?}");
        let table_start = transport.find("export const GAME_EVENTS").expect("GAME_EVENTS がある");
        let table = &transport[table_start..];
        let table = &table[..table.find(']').expect("配列の閉じ")];
        for name in &emitted {
            assert!(
                table.contains(&format!("\"{name}\"")),
                "backend が emit する `{name}` が transport.ts の GAME_EVENTS に無い = 誰にも届かない"
            );
        }
    }

    /// 【failures #98 の棚卸し】非致命の失敗を eprintln だけで済ませていた 3 経路の返りに、
    /// 警告の欄が**常に**載る (None/空でも欄が在る = frontend の型がそのまま読める)。
    /// 出所メタが書けない (更新検知が無効になる) / 参照画像が合計上限で落ちた、は
    /// 「動くが期待した効果が出ない」形で沈黙するので、返りに載せて見せる。
    #[test]
    fn non_fatal_warnings_ride_on_the_result_dtos() {
        let v = serde_json::to_value(InstalledPackage {
            path: "p".into(),
            title: "t".into(),
            warning: None,
        })
        .unwrap();
        assert!(v.as_object().unwrap().contains_key("warning"));
        assert!(v["warning"].is_null());
        let v = serde_json::to_value(UpdateResult {
            title: "t".into(),
            from_version: None,
            to_version: None,
            warning: Some("出所メタを更新できませんでした".into()),
        })
        .unwrap();
        assert_eq!(v["warning"], "出所メタを更新できませんでした");
        let v = serde_json::to_value(GeneratedImageView {
            data_url: "data:".into(),
            prompt: "p".into(),
            mime: "image/png".into(),
            dropped_refs: vec!["ref3.webp".into()],
            history_warning: None,
        })
        .unwrap();
        assert_eq!(v["dropped_refs"], serde_json::json!(["ref3.webp"]));
        // spec 37: 履歴への書き込み失敗も欄として常に載る (null = 失敗なし)。
        assert!(v.as_object().unwrap().contains_key("history_warning"));
        assert!(v["history_warning"].is_null());
    }
}
