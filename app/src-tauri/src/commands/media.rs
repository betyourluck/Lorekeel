//! 挿絵 (spec 24 / 37)・参照ストック (spec 27)・読み上げ (spec 36) の command。

use std::path::{Path, PathBuf};

use harness::{resolve_asset, AssetKind};
use llm_client::LlmClient;
use serde::Serialize;
use tauri::Manager;

use crate::{image_gen, image_history, ref_stock, tts};
use crate::commands::config::persist_config;
use crate::commands::files::{open_in_file_manager, resolve_log_dir};
use crate::commands::saves::{package_save_stem, refs_dir};
use crate::session::{GameSession, SharedSession};
use crate::usage::UsageState;

// --- spec 24: 画像生成 (挿絵) ------------------------------------------------------------

/// 既定の挿絵フォルダ (`app_data_dir/images`、ログと同じ流儀)。
pub(crate) fn default_image_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("images"))
}

pub(crate) fn resolve_image_dir(app: &tauri::AppHandle, folder: &str) -> Result<PathBuf, String> {
    if folder.trim().is_empty() {
        default_image_dir(app).ok_or_else(|| "アプリデータ置き場を解決できません".to_string())
    } else {
        Ok(PathBuf::from(folder.trim()))
    }
}

#[tauri::command]
pub(crate) fn get_default_image_dir(app: tauri::AppHandle) -> String {
    default_image_dir(&app).map(|d| d.to_string_lossy().into_owned()).unwrap_or_default()
}

#[tauri::command]
pub(crate) fn open_image_folder(app: tauri::AppHandle, folder: String) -> Result<(), String> {
    let dir = resolve_image_dir(&app, &folder)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("フォルダを作成できません: {e}"))?;
    open_in_file_manager(&dir)
}

/// API キーの env 名 (契約 config_sources)。comfy は鍵を持たない。
pub(crate) fn image_api_key_env(provider: image_gen::Provider) -> Option<&'static str> {
    match provider {
        image_gen::Provider::Openai => Some("IMAGE_API_KEY_OPENAI"),
        image_gen::Provider::Gemini => Some("IMAGE_API_KEY_GEMINI"),
        image_gen::Provider::Meta => Some("IMAGE_API_KEY_META"),
        image_gen::Provider::Xai => Some("IMAGE_API_KEY_XAI"),
        image_gen::Provider::Comfy => None,
    }
}

pub(crate) fn image_api_key(provider: image_gen::Provider) -> String {
    image_api_key_env(provider)
        .and_then(|k| std::env::var(k).ok())
        .unwrap_or_default()
}

/// 画像生成の API キー (設定タブの初期値。LLM キーと同じ信頼水準で UI は伏せ字表示)。
#[derive(Serialize)]
pub(crate) struct ImageApiKeysView {
    pub(crate) openai: String,
    pub(crate) gemini: String,
    pub(crate) meta: String,
    pub(crate) xai: String,
}

#[tauri::command]
pub(crate) fn get_image_api_keys() -> ImageApiKeysView {
    ImageApiKeysView {
        openai: image_api_key(image_gen::Provider::Openai),
        gemini: image_api_key(image_gen::Provider::Gemini),
        meta: image_api_key(image_gen::Provider::Meta),
        xai: image_api_key(image_gen::Provider::Xai),
    }
}

/// API キーの保存: プロセス env を即時差し替え + `app_data/.env` へ永続化 (set_llm_config 同型)。
#[tauri::command]
pub(crate) fn set_image_api_key(
    app: tauri::AppHandle,
    provider: image_gen::Provider,
    api_key: String,
) -> Result<(), String> {
    let Some(key_name) = image_api_key_env(provider) else {
        return Ok(()); // comfy は鍵を持たない
    };
    std::env::set_var(key_name, &api_key);
    persist_config(&app, &[(key_name.to_string(), api_key)]).map(|_| ())
}

/// 接続テスト (画像は作らない)。
#[tauri::command]
pub(crate) async fn image_gen_probe(config: image_gen::ImageGenConfig) -> Result<String, String> {
    let key = image_api_key(config.provider);
    image_gen::probe(&config, &key).await.map_err(|e| e.to_string())
}

/// 生成結果 (frontend へ)。
#[derive(Serialize)]
pub(crate) struct GeneratedImageView {
    /// 表示用 data URL (img-src data: は開いている)。
    pub(crate) data_url: String,
    /// **最終送信文字列** (spec 27 B-5)。手書きならそれ自身、そうでなければ
    /// 「スタイル原文 + プロンプト書きの出力」の合成結果 — UI が「送られた文」を示す。
    pub(crate) prompt: String,
    pub(crate) mime: String,
    /// 送信合計の上限 (`ref_stock::SEND_TOTAL_MAX_BYTES`) を超えて**送らなかった**参照画像の名前
    /// (後ろから落とす)。参照ストックの一覧は 1 枚ごとの省略理由を出すが、合計での切り捨ては
    /// 生成時にしか決まらないので、ここで返して frontend がトーストへ (黙ると「参照が効かない」
    /// としか見えない = #83 と同じ症状。failures #98 の棚卸し)。
    pub(crate) dropped_refs: Vec<String>,
    /// 履歴 (spec 37) への書き込みに失敗したときの理由。生成そのものは成功しているので Err にせず、
    /// frontend がトーストで告げる (沈黙にしない = failures #98 の線)。
    pub(crate) history_warning: Option<String>,
}

/// 挿絵を 1 枚生成する (契約 commands.generate_image)。
///
/// ロックは**二度に分けて**取る: ①素材 (scenario/state/語り) と GM の LLM 設定・場面世代を写す
/// → ロックを離す → プロンプト書き (generate) と画像 HTTP (数十秒〜分) を**ロック無しで**待つ →
/// ②再ロックして世代が一致すれば原本を置く。生成の間ターンが回せなくなるのを避けるため。
/// 世代不一致 (生成中に新規/ロード/遷移) は破棄して Err (トーストに理由)。
/// spec 36: 読み上げの OpenAI 互換経路 (1 文を合成して base64 で返す)。鍵は持たない。
/// 失敗は `TtsRouteError` (serde tag `kind`) のまま返し、frontend が 4 種を区別して文面にする。
#[tauri::command]
pub(crate) async fn synthesize_speech(
    config: tts::TtsRouteConfig,
    text: String,
) -> Result<tts::SpeechView, tts::TtsRouteError> {
    tts::synthesize(&config, &text).await
}

#[tauri::command]
pub(crate) async fn generate_image(
    app: tauri::AppHandle,
    config: image_gen::ImageGenConfig,
    // direction = この一枚への追加指示 (spec 27 B-2、揮発。プロンプト書きへ渡す)。
    // prompt_override = 手書きの最終プロンプト (B-3)。**非空ならプロンプト書きを呼ばず
    // verbatim で送る** — ダイアログに見えているものがそのまま送られる。
    direction: Option<String>,
    prompt_override: Option<String>,
    // 履歴 (spec 37) の置き場 = 設定「ログ」のフォルダ (空なら既定 app_data/logs)。
    // `generated_images/` はその下に切る。
    history_folder: Option<String>,
    session: tauri::State<'_, SharedSession>,
) -> Result<GeneratedImageView, String> {
    // ① 素材を写す (参照ストック spec 27 もここで読む — パッケージのフォルダは session が知る)。
    let (messages, llm_config, seq, refs, dropped_refs, stem) = {
        let guard = session.lock().await;
        let sess = guard
            .as_ref()
            .ok_or("ゲームが開始されていません (先に new_game を呼んでください)")?;
        let max = image_gen::max_refs(config.provider);
        // **package の settings_sheets は種**。効くのはセッションフォルダの現物だけ (spec 27)。
        let dir = session_refs_dir(&app, sess, max)?;
        let (sheets, _skipped) = ref_stock::load_refs(&dir, max);
        // 送信合計の上限 — Gemini の inline は base64 で 4/3 に膨らむので、超過は後ろから落とす。
        let sizes: Vec<(String, u64)> =
            sheets.iter().map(|s| (s.name.clone(), s.bytes.len() as u64)).collect();
        let (keep, dropped) = ref_stock::trim_to_total(&sizes, ref_stock::SEND_TOTAL_MAX_BYTES);
        if !dropped.is_empty() {
            eprintln!("[image] 参照の合計が上限を超えたので落としました: {dropped:?}");
        }
        let refs: Vec<image_gen::RefImage> = sheets
            .into_iter()
            .take(keep)
            .map(|s| image_gen::RefImage { name: s.name, mime: s.mime.to_string(), bytes: s.bytes })
            .collect();
        let style = match config.style() {
            image_gen::PromptStyle::Tags => harness::ImagePromptStyle::Tags,
            image_gen::PromptStyle::Prose => harness::ImagePromptStyle::Prose,
        };
        let req = harness::build_image_prompt_request(
            &sess.scenario,
            &sess.state,
            sess.last_narration(),
            &config.user_prefix,
            direction.as_deref().unwrap_or_default(),
            style,
            refs.len(),
        );
        (
            harness::image_prompt_messages(&req),
            sess.client.config().clone(),
            sess.scene_seq,
            refs,
            dropped,
            // 履歴の鍵 (spec 37 D2)。世代が合わず表示を捨てる絵も書くので、ロックの外で使えるよう写す。
            package_save_stem(&sess.package_root),
        )
    };
    // 手書き (prompt_override) があるならプロンプト書きは**呼ばない** — 手書きが最終形なので、
    // LLM を通す意味が無いうえ、待ち時間と課金だけ増える (spec 27 B-3)。
    let override_text = prompt_override.unwrap_or_default();
    let prompt = if override_text.trim().is_empty() {
        let writer = LlmClient::new(llm_config)
            .map_err(|e| e.to_string())?
            .with_role("image_prompt")
            .with_usage_sink(app.state::<UsageState>().sink());
        let scene =
            tokio::time::timeout(std::time::Duration::from_secs(60), writer.generate(messages))
                .await
                .map_err(|_| "プロンプト書きがタイムアウトしました (60 秒)".to_string())?
                .map_err(|e| format!("プロンプト書きに失敗: {e}"))?;
        let scene = llm_client::strip_reasoning_blocks(&scene).trim().trim_matches('"').to_string();
        if scene.trim().is_empty() {
            return Err("プロンプト書きが空の応答を返しました".into());
        }
        // **スタイルは LLM を通さず原文のまま前置きする** (通すと言い換えられ、タグ列の原文が
        // 保たれない = spec 27 の動機 2)。
        harness::compose_image_prompt(&config.user_prefix, &scene, "")
    } else {
        harness::compose_image_prompt("", "", &override_text)
    };
    // 画像 HTTP (ロック無し)。
    let key = image_api_key(config.provider);
    // seed 固定 (spec 27 B-4): 参照やプロンプトを差し替えて比べるには、サンプリングの運を
    // 止めないと差が読めない。固定しないときは従来どおり毎回引き直す。
    let seed = if config.lock_seed {
        config.seed
    } else {
        u64::from(std::process::id())
            ^ (seq.wrapping_mul(0x9E37_79B9_7F4A_7C15))
            ^ (std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0))
    };
    let generated = image_gen::generate(&config, &key, &prompt, seed, &refs)
        .await
        .map_err(|e| e.to_string())?;
    // 利用量 (spec 30 Phase B)。世代不一致で捨てる場合でも課金は起きているので先に記録する。
    app.state::<UsageState>().record_image(config.provider.as_str(), &generated.usage);
    // 履歴 (spec 37 D3/D4): 成功した絵は世代を問わず書く。失敗は警告に畳んで生成は通す。
    let history_warning = match resolve_log_dir(&app, history_folder.as_deref().unwrap_or_default()) {
        Ok(log_dir) => {
            let dir = image_history::dir_under(&log_dir);
            image_history::save(&dir, &stem, unix_ms_now(), &generated.mime, &generated.bytes)
                .err()
                .map(|e| format!("履歴への保存に失敗しました ({}): {e}", dir.display()))
        }
        Err(e) => Some(format!("履歴の置き場を解決できません: {e}")),
    };
    // ② 世代が一致するときだけ置く。
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが終了しています")?;
    if sess.scene_seq != seq {
        return Err("場面が変わったため生成した挿絵を破棄しました (履歴には残っています)".into());
    }
    let data_url = image_gen::data_url(&generated.mime, &generated.bytes);
    sess.last_image = Some((generated.mime.clone(), generated.bytes));
    Ok(GeneratedImageView { data_url, prompt, mime: generated.mime, dropped_refs, history_warning })
}

/// 現在時刻の unix ミリ秒 (履歴のファイル名)。時計が 1970 より前なら 0。
pub(crate) fn unix_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 履歴フォルダを解決し asset:// のスコープへ許す (サムネイルとプレビューはこの経路で描く)。
pub(crate) fn history_dir_allowed(app: &tauri::AppHandle, folder: &str) -> Result<PathBuf, String> {
    let dir = image_history::dir_under(&resolve_log_dir(app, folder)?);
    if dir.is_dir() {
        let _ = app.asset_protocol_scope().allow_directory(&dir, false);
    }
    Ok(dir)
}

/// 挿絵の履歴 (spec 37): 現在のセッションのパッケージの絵だけを新しい順で返す。
/// 一覧はフォルダを読んで組む (索引は持たない)。フォルダ不在は空。
#[tauri::command]
pub(crate) async fn list_generated_images(
    app: tauri::AppHandle,
    folder: Option<String>,
    session: tauri::State<'_, SharedSession>,
) -> Result<Vec<image_history::Entry>, String> {
    let stem = {
        let guard = session.lock().await;
        let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
        package_save_stem(&sess.package_root)
    };
    let dir = history_dir_allowed(&app, folder.as_deref().unwrap_or_default())?;
    Ok(image_history::list(&dir, &stem))
}

/// 履歴から 1 枚消す (spec 37 D6)。この盤面の履歴ファイルの名前でなければ拒む。返りは更新後の一覧。
#[tauri::command]
pub(crate) async fn delete_generated_image(
    app: tauri::AppHandle,
    folder: Option<String>,
    file_name: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<Vec<image_history::Entry>, String> {
    let stem = {
        let guard = session.lock().await;
        let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
        package_save_stem(&sess.package_root)
    };
    let dir = history_dir_allowed(&app, folder.as_deref().unwrap_or_default())?;
    image_history::delete(&dir, &stem, &file_name)?;
    Ok(image_history::list(&dir, &stem))
}

/// 履歴の 1 枚を OS の保存ダイアログで選んだ場所へ**コピー**する (spec 37 追補, 2026-11-26
/// ユーザー要望「ゴミ箱の左にダウンロードマーク → 保存先を選んでコピー」)。元のファイルは残す。
///
/// 名前の検査 (この盤面の履歴ファイルだけ) はダイアログを開く**前**に済ませ、読めない名前では
/// ダイアログを出さない。stem はセッションから取るので async にし、ダイアログだけを
/// `run_on_main_thread` でメインスレッドへ渡す (`pick_package_folder` が同期 command にしている
/// のと同じ理由 = モーダルのメッセージポンプ。同期 command にするとセッションのロックを
/// メインスレッドで待つことになり、ターンの処理中は画面ごと固まる)。
/// 返りは書いたパス、キャンセルなら None。
#[tauri::command]
pub(crate) async fn export_generated_image(
    app: tauri::AppHandle,
    folder: Option<String>,
    file_name: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<Option<String>, String> {
    let stem = {
        let guard = session.lock().await;
        let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
        package_save_stem(&sess.package_root)
    };
    let dir = image_history::dir_under(&resolve_log_dir(&app, folder.as_deref().unwrap_or_default())?);
    if image_history::parse(&stem, &file_name).is_none() {
        return Err(format!("この盤面の履歴ではありません: {file_name}"));
    }
    if !dir.join(&file_name).is_file() {
        return Err(format!("書き出す挿絵が見つかりません: {file_name}"));
    }
    let ext = file_name.rsplit_once('.').map(|(_, e)| e.to_string()).unwrap_or_else(|| "png".into());
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<PathBuf>>();
    let default_name = file_name.clone();
    app.run_on_main_thread(move || {
        let exts: Vec<&str> = if ext == "jpg" { vec!["jpg", "jpeg"] } else { vec![ext.as_str()] };
        let chosen = rfd::FileDialog::new()
            .set_title("挿絵を書き出す")
            .set_file_name(&default_name)
            .add_filter(format!("{} 画像", ext.to_uppercase()), &exts)
            .save_file();
        let _ = tx.send(chosen);
    })
    .map_err(|e| format!("保存ダイアログを開けません: {e}"))?;
    let Some(chosen) = rx.await.map_err(|_| "保存ダイアログから応答がありません".to_string())? else {
        return Ok(None);
    };
    let written = image_history::export(&dir, &stem, &file_name, &chosen)?;
    Ok(Some(written.to_string_lossy().into_owned()))
}

/// セッションの参照フォルダを返す (無ければ**初回だけ**パッケージの種を写す、spec 27 決定 3)。
/// 写し取りは「フォルダが存在しないとき」だけで、ファイル数は見ない (全削除で空になっても
/// 初期化済み) — 判定材料をフォルダの存在ひとつに寄せ、マーカーという第二の真実源を作らない。
pub(crate) fn session_refs_dir(
    app: &tauri::AppHandle,
    sess: &GameSession,
    max: usize,
) -> Result<PathBuf, String> {
    let dir = refs_dir(app, &sess.package_root).ok_or("app_data_dir を解決できない")?;
    ref_stock::ensure_seeded(&dir, &sess.package_root, max)
        .map_err(|e| format!("参照画像の写し取りに失敗: {e}"))?;
    Ok(dir)
}

/// 設定タブ / 入れ替えダイアログが見る**実効値** (spec 27 A-7)。package の種でなく
/// セッションフォルダの現物を返す — ここが実際に送られる列でないと、置いたのに効かない
/// ときの理由が見えなくなる。出所 (同梱由来/プレイヤー) は持たない (決定 11)。
#[derive(Serialize)]
pub(crate) struct SettingsSheetsView {
    /// セッションフォルダの絶対パス (フォルダを開くボタン用)。
    pub(crate) dir: String,
    /// 送る順 (名前, bytes)。前詰め不変条件により ref1..k の順 = ワイヤの `%ref_1%..` と一致。
    pub(crate) picked: Vec<(String, u64)>,
    /// スキップ (名前, 理由 oversize|unsupported|over_limit)。
    pub(crate) skipped: Vec<(String, String)>,
    /// このプロバイダの枠数 (`MAX_REFS`)。UI はこれだけ枠を並べる。
    pub(crate) max: usize,
}

#[tauri::command]
pub(crate) async fn list_settings_sheets(
    app: tauri::AppHandle,
    provider: image_gen::Provider,
    session: tauri::State<'_, SharedSession>,
) -> Result<SettingsSheetsView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let max = image_gen::max_refs(provider);
    let dir = session_refs_dir(&app, sess, max)?;
    Ok(sheets_view(&dir, max))
}

/// セッションフォルダの現物 → view (3 つの変更コマンドも同じ形を返す = 1 往復で UI が更新される)。
pub(crate) fn sheets_view(dir: &Path, max: usize) -> SettingsSheetsView {
    let (sheets, skipped) = ref_stock::load_refs(dir, max);
    SettingsSheetsView {
        max,
        dir: dir.to_string_lossy().into_owned(),
        picked: sheets.into_iter().map(|s| (s.name, s.bytes.len() as u64)).collect(),
        skipped: skipped
            .into_iter()
            .map(|(name, reason)| {
                let reason = match reason {
                    ref_stock::RefSkip::Oversize => "oversize",
                    ref_stock::RefSkip::OverLimit => "over_limit",
                    ref_stock::RefSkip::Unrecognized => "unrecognized",
                };
                (name, reason.to_string())
            })
            .collect(),
    }
}

/// 直近の挿絵を参照の枠へ入れる (spec 27 A-4「入れ替え」)。**原本 bytes は backend が持ったまま**
/// で、frontend は画像を持ち回らない (IPC に bytes を流さない)。8MB 超は弾く (決定 8)。
#[tauri::command]
pub(crate) async fn set_reference_slot(
    app: tauri::AppHandle,
    provider: image_gen::Provider,
    slot: usize,
    session: tauri::State<'_, SharedSession>,
) -> Result<SettingsSheetsView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let (mime, bytes) = sess.last_image.as_ref().ok_or("参照に入れる挿絵がありません")?;
    let max = image_gen::max_refs(provider);
    let dir = session_refs_dir(&app, sess, max)?;
    ref_stock::put_slot(&dir, slot, mime, bytes, max)?;
    Ok(sheets_view(&dir, max))
}

/// ローカルファイルを参照の枠へ入れる (spec 27 追補、2026-08-24)。**bytes は raw body** で受ける
/// (JSON の number[] は 8MB で数千万要素になる)。WebView が WebP へ変換・縮小してから送る建前
/// だが、mime は**先頭バイトで嗅ぎ分けて**申告を信じない。枠番号とプロバイダはヘッダ。
#[tauri::command]
pub(crate) async fn put_reference_bytes(
    app: tauri::AppHandle,
    request: tauri::ipc::Request<'_>,
    session: tauri::State<'_, SharedSession>,
) -> Result<SettingsSheetsView, String> {
    let header = |name: &str| -> Option<String> {
        request.headers().get(name).and_then(|v| v.to_str().ok()).map(|s| s.to_string())
    };
    let slot: usize = header("x-slot").and_then(|s| s.parse().ok()).ok_or("枠番号がありません")?;
    let provider: image_gen::Provider = header("x-provider")
        .and_then(|p| serde_json::from_value(serde_json::Value::String(p)).ok())
        .ok_or("プロバイダが不明です")?;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("画像の本体がありません".into());
    };
    let mime = ref_stock::sniff_mime(bytes).ok_or("参照にできない形式です (png/jpg/webp のみ)")?;
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let max = image_gen::max_refs(provider);
    let dir = session_refs_dir(&app, sess, max)?;
    ref_stock::put_slot(&dir, slot, mime, bytes, max)?;
    Ok(sheets_view(&dir, max))
}

/// 同梱アセット (顔アイコン等) を参照の枠へ入れる (spec 27 追補、2026-08-26 ユーザー要望)。
///
/// **spec 25 が意図的に捨てた「誰の参照か」を、機械に推測させずに人が手で置く形で取り戻す経路**
/// — 右ペインの顔アイコンを枠へドラッグすると、そのキャラの絵が参照として送られる。engine も
/// 挿絵の機構も「誰の絵か」を知らないままでよい (照合しないという spec 25 の決定は不変)。
///
/// frontend は**アセット ID しか運ばない** (`set_reference_slot` と同じ流儀で IPC に bytes を
/// 流さない)。ID の検証は `resolve_asset` が担う (`^[A-Za-z0-9._-]{1,64}$` + `..` 除外 =
/// トラバーサル遮断、spec 01 Phase 0)。**mime は先頭バイトで嗅ぎ分ける** ので、`.svg` の
/// アイコン (houkago の moka.svg 等) はここで「参照にできない形式」として弾かれる — 画像
/// モデルは SVG を受け取れないので、静かに送って失敗させるより名指しで断る方がよい。
#[tauri::command]
pub(crate) async fn put_reference_from_asset(
    app: tauri::AppHandle,
    provider: image_gen::Provider,
    slot: usize,
    icon: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<SettingsSheetsView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let path = resolve_asset(&sess.package_root, AssetKind::Images, &icon)
        .ok_or("その画像がパッケージに見つかりません")?;
    let bytes = std::fs::read(&path).map_err(|e| format!("画像を読めません: {e}"))?;
    let mime = ref_stock::sniff_mime(&bytes)
        .ok_or("参照にできない形式です (png/jpg/webp のみ — SVG のアイコンは使えません)")?;
    let max = image_gen::max_refs(provider);
    let dir = session_refs_dir(&app, sess, max)?;
    ref_stock::put_slot(&dir, slot, mime, &bytes, max)?;
    Ok(sheets_view(&dir, max))
}

/// 生成済みの挿絵 (spec 37 の履歴フォルダ) から参照に入れる画像を OS のファイル選択ダイアログで
/// 選ばせる (spec 37 追補、2026-11-01 ユーザー要望「生成済みフォルダから」)。`pick_package_folder` と
/// 同じく rfd の custom command (= 同期・メインスレッド)。初期フォルダは `<ログフォルダ>/generated_images`
/// で、まだ無ければ作ってから開く (無いフォルダは初期位置に使えず OS の既定位置に落ちる)。
/// ダイアログの中で別のフォルダへ移って選んでもよい — 中身の検査は読む側 (`put_reference_from_path`)
/// が先頭バイトで行う。返りは選ばれた絶対パス、キャンセルなら None。
#[tauri::command]
pub(crate) fn pick_generated_image(app: tauri::AppHandle, folder: Option<String>) -> Result<Option<String>, String> {
    let log_dir = resolve_log_dir(&app, folder.as_deref().unwrap_or_default())?;
    let dir = image_history::dir_under(&log_dir);
    let _ = std::fs::create_dir_all(&dir);
    let mut dialog = rfd::FileDialog::new()
        .set_title("参照に入れる画像を選択")
        .add_filter("画像 (png / jpg / webp)", &["png", "jpg", "jpeg", "webp"]);
    if dir.is_dir() {
        dialog = dialog.set_directory(&dir);
    }
    Ok(dialog.pick_file().map(|p| p.to_string_lossy().into_owned()))
}

/// ディスク上の画像 (= `pick_generated_image` で選んだパス) を参照の枠へ入れる (spec 37 追補)。
/// bytes は backend が読むので IPC にはパスしか乗らない (`put_reference_from_asset` と同じ流儀)。
/// 大きさと mime は `ref_stock::read_image_file` が中身で判定する (拡張子の申告を信じない)。
#[tauri::command]
pub(crate) async fn put_reference_from_path(
    app: tauri::AppHandle,
    provider: image_gen::Provider,
    slot: usize,
    path: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<SettingsSheetsView, String> {
    let (mime, bytes) = ref_stock::read_image_file(Path::new(&path))?;
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let max = image_gen::max_refs(provider);
    let dir = session_refs_dir(&app, sess, max)?;
    ref_stock::put_slot(&dir, slot, mime, &bytes, max)?;
    Ok(sheets_view(&dir, max))
}

/// 参照の枠を消して後続を前へ詰める (spec 27 A-4「削除」/ 前詰め不変条件)。0 枚まで消せる
/// = 参照なし生成に戻る (spec 25 の byte 一致経路がそのまま受ける)。
#[tauri::command]
pub(crate) async fn delete_reference_slot(
    app: tauri::AppHandle,
    provider: image_gen::Provider,
    slot: usize,
    session: tauri::State<'_, SharedSession>,
) -> Result<SettingsSheetsView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let max = image_gen::max_refs(provider);
    let dir = session_refs_dir(&app, sess, max)?;
    ref_stock::delete_slot(&dir, slot)?;
    Ok(sheets_view(&dir, max))
}

/// 同梱の参照画像を入れ直す (spec 27 A-4)。**写し取りの初回限定を破る唯一の経路**で、
/// 現物を捨ててパッケージの種で置き換える。削除の不可逆性はこのボタンが解消する。
#[tauri::command]
pub(crate) async fn reseed_reference_stock(
    app: tauri::AppHandle,
    provider: image_gen::Provider,
    session: tauri::State<'_, SharedSession>,
) -> Result<SettingsSheetsView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let max = image_gen::max_refs(provider);
    let dir = refs_dir(&app, &sess.package_root).ok_or("app_data_dir を解決できない")?;
    ref_stock::seed_from_package(&dir, &sess.package_root, max)
        .map_err(|e| format!("入れ直しに失敗しました: {e}"))?;
    Ok(sheets_view(&dir, max))
}

/// 直近の挿絵を設定フォルダへ保存する (契約 storage)。返り値は書いた絶対パス。
#[tauri::command]
pub(crate) async fn save_generated_image(
    app: tauri::AppHandle,
    folder: String,
    stamp: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<String, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let (mime, bytes) = sess.last_image.as_ref().ok_or("保存する挿絵がありません")?;
    let pkg_name = sess
        .package_root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut name = image_gen::image_file_name(&stamp, &pkg_name, &sess.scenario.title, sess.state.turn);
    if mime == "image/jpeg" {
        name = name.replace(".png", ".jpg");
    } else if mime == "image/webp" {
        name = name.replace(".png", ".webp");
    }
    let dir = resolve_image_dir(&app, &folder)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("フォルダを作成できません: {e}"))?;
    let path = dir.join(&name);
    std::fs::write(&path, bytes).map_err(|e| format!("書き込みに失敗しました: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}
