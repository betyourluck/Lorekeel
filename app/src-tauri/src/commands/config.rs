//! 設定 — LLM の接続・要約 / 編集のプロファイル・開発者モード・Jev・UI 設定・資格情報ストア。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::Manager;

use crate::{secret_store, settings_store};
use crate::config_env_path;

/// LLM 接続設定の view (設定ダイアログの AIモデルタブ用)。ローカル app ゆえ api_key も返す
/// (ユーザー自身の鍵を編集できるようにする)。
#[derive(Serialize)]
pub(crate) struct LlmConfigView {
    pub(crate) base_url: String,
    pub(crate) model: String,
    pub(crate) api_key: String,
    /// tool-use (function calling) を使うか。さくら等 tool_choice 非対応サーバはオフにする。
    pub(crate) use_tools: bool,
    /// 思考の深さ (`LLM_EFFORT`)。**空 = 未設定 = 送らない**。値は low|medium|high|xhigh|max。
    /// GM だけに効く (要約・編集のプロファイルは `profile_overrides` が effort:None を明示)。
    pub(crate) effort: String,
    /// 出力上限 (`LLM_MAX_TOKENS`)。**空 = 未設定 = llm_client の既定 4096**。
    /// 既定値を frontend に焼かない (`timeout_secs` の「0 は既定」と同じ流儀)。
    pub(crate) max_tokens: String,
    /// spec 35 の逃げ道: 台詞の話者を緩く扱う (`LLM_LENIENT_SPEAKERS`、既定 false)。引けない話者名の段を
    /// 却下せず地の文に降ろす (弱いモデル向け)。判定は llm_client の `flag_on` と同じ。
    pub(crate) lenient_speakers: bool,
}

/// `LLM_USE_TOOLS` を解釈する (既定 true。"false"/"0"/"no"/"off" のみ false)。config.rs と同基準。
pub(crate) fn parse_use_tools() -> bool {
    std::env::var("LLM_USE_TOOLS")
        .ok()
        .map(|v| !matches!(v.trim().to_ascii_lowercase().as_str(), "false" | "0" | "no" | "off"))
        .unwrap_or(true)
}

/// 現在の LLM 設定 (プロセス env = 起動時 .env 由来) を返す。AIモデルタブの初期値。
#[tauri::command]
pub(crate) fn get_llm_config() -> LlmConfigView {
    let opt = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    LlmConfigView {
        // 既定を焼き込まない (2026-08-20 ユーザーFB): 旧既定 gpt-4o-mini が「これが使える」
        // という誤解を生んだ (一般の受領者は AI を無料と思っていることが多い)。未設定は空欄 —
        // 空のままゲームを始めれば from_env が「設定 → AIモデル で〜」と言う。
        base_url: opt("LLM_BASE_URL").unwrap_or_default(),
        model: opt("LLM_MODEL").unwrap_or_default(),
        api_key: std::env::var("LLM_API_KEY").unwrap_or_default(),
        use_tools: parse_use_tools(),
        effort: opt("LLM_EFFORT").unwrap_or_default(),
        max_tokens: opt("LLM_MAX_TOKENS").unwrap_or_default(),
        lenient_speakers: llm_client::flag_on(std::env::var("LLM_LENIENT_SPEAKERS").ok().as_deref()),
    }
}

/// 保存前に `LLM_EFFORT` / `LLM_MAX_TOKENS` の値を検める (純粋・テスト可)。
///
/// **書く前に弾くのが要点** — 不正な effort を .env に書くと `LlmConfig::from_env` が
/// Config エラーを返し、**次にゲームを始めようとした人が「設定できたのに始められない」**
/// に落ちる。設定 UI から自分の首を絞められる経路を作らない。空文字はどちらも「未設定」
/// (`env_opt` が空を None に落とすので、行を消さずに『送らない』を表せる)。
pub(crate) fn validate_llm_tuning(effort: &str, max_tokens: &str) -> Result<(), String> {
    let e = effort.trim();
    // 語彙は **llm_client の parser に委ねる** — 表をこちらへ写すと必ずずれる
    // (`x-high` の別名のような差が、UI だけ弾く形で静かに出る)。
    if !e.is_empty() {
        llm_client::Effort::parse(e).map_err(|err| err.to_string())?;
    }
    let m = max_tokens.trim();
    if !m.is_empty() {
        match m.parse::<u32>() {
            Ok(n) if n > 0 => {}
            _ => return Err(format!("出力上限 '{m}' を解釈できません (1 以上の整数)")),
        }
    }
    Ok(())
}

/// LLM 設定を更新する: プロセス env を即時差し替え (次の new_game の from_env が反映) +
/// `app_data_dir/.env` へ永続化 (再起動後も効く。配布 exe でも書ける — 旧 repo_root/.env は
/// インストール版で存在せず保存に失敗していた)。AIモデルタブの保存。
#[tauri::command]
// 引数は IPC の形 (frontend の invoke の欄) そのもの — 構造体に包むと frontend の呼び出しも変わる。
#[allow(clippy::too_many_arguments)]
pub(crate) fn set_llm_config(
    app: tauri::AppHandle,
    base_url: String,
    model: String,
    api_key: String,
    use_tools: bool,
    effort: String,
    max_tokens: String,
    lenient_speakers: bool,
) -> Result<Vec<String>, String> {
    // 0) 値を検めてから書く (不正値を .env に置くと次の new_game が Config エラーで落ちる)。
    validate_llm_tuning(&effort, &max_tokens)?;
    let effort = effort.trim().to_string();
    let max_tokens = max_tokens.trim().to_string();
    // 1) プロセス env を更新 (この後の new_game が拾う)。edition 2021 ゆえ set_var は safe。
    let use_tools_s = if use_tools { "true" } else { "false" };
    std::env::set_var("LLM_BASE_URL", &base_url);
    std::env::set_var("LLM_MODEL", &model);
    std::env::set_var("LLM_API_KEY", &api_key);
    std::env::set_var("LLM_USE_TOOLS", use_tools_s);
    // **空文字で上書きするのが「未設定」の表し方** — env_opt が空を None に落とすので、
    // .env の行を消さずに「送らない」を表せる (upsert_env に行削除の機能は無い)。
    std::env::set_var("LLM_EFFORT", &effort);
    std::env::set_var("LLM_MAX_TOKENS", &max_tokens);
    // spec 35 の逃げ道 (登録モデルごと)。false も明示して書く (前の登録の true を残さない)。
    let lenient_s = if lenient_speakers { "true" } else { "false" };
    std::env::set_var("LLM_LENIENT_SPEAKERS", lenient_s);
    // 2) app_data_dir/.env に永続化 (再起動後も効く)。親フォルダは初回に作る。
    let updates = [
        ("LLM_BASE_URL".to_string(), base_url),
        ("LLM_MODEL".to_string(), model),
        ("LLM_API_KEY".to_string(), api_key),
        ("LLM_USE_TOOLS".to_string(), use_tools_s.to_string()),
        ("LLM_EFFORT".to_string(), effort),
        ("LLM_MAX_TOKENS".to_string(), max_tokens),
        ("LLM_LENIENT_SPEAKERS".to_string(), lenient_s.to_string()),
    ];
    let store_warnings = persist_config(&app, &updates)?;
    // 3) 組み合わせの警告を返す (`LlmConfig::warnings`)。**この呼び出しが production 初**
    //    — 守り自体は spec 12 Phase B から在ったのにテストからしか呼ばれておらず、
    //    「思考が本文を食い潰す」も「effort + temperature で 400」も人に届いていなかった。
    //    設定を書き換えた直後がこれを見せる唯一の適時。
    //    spec 34: 鍵を資格情報ストアに置けず .env へ退避したときも同じ経路で言う。
    let mut warnings = store_warnings;
    warnings.extend(llm_client::LlmConfig::from_env().map(|c| c.warnings()).unwrap_or_default());
    Ok(warnings)
}

/// あらすじ要約用 LLM 設定の view (spec 10)。enabled=false なら GM と同じ client を共用する。
#[derive(Serialize)]
pub(crate) struct SummaryLlmConfigView {
    pub(crate) base_url: String,
    pub(crate) model: String,
    pub(crate) api_key: String,
    /// base_url か model のどちらかが設定されていれば true (summary_from_env の有効判定と同基準)。
    pub(crate) enabled: bool,
    /// 要約 1 回のタイムアウト秒 (`SUMMARY_LLM_TIMEOUT_SECS`)。**0 = 未設定 = harness の既定**
    /// (`SYNOPSIS_TIMEOUT_SECS` = 60)。画像生成の `timeout_secs: None` と同じ「0 は既定」流儀で、
    /// 既定値を frontend に焼かない (既定は harness 側の単一定義)。
    pub(crate) timeout_secs: u64,
}

/// 直前の語りを何ターン分そのまま GM に渡すか (`LOREKEEL_RECENT_TURNS`、2026-09-13)。
/// **0 = 未設定 = harness の既定** ([`harness::RECENT_NARRATIONS_DEFAULT`] = 3)。設定「AIモデル」タブの初期値。
#[tauri::command]
pub(crate) fn get_recent_turns() -> u32 {
    recent_turns_setting(harness::env_var("RECENT_TURNS").as_deref())
}

/// 設定表示用の解釈 (純関数): 未設定・空・不正は 0 (= 既定を選択中)、それ以外は**選んだ値をそのまま**。
/// 実効値の解釈 (既定への丸め・上限) は harness の `parse_recent_turns` が持つ — 丸めた値を
/// 見せると「保存したのに違う数字」に映るので、表示は選んだ値、効き方は harness、と分ける。
pub(crate) fn recent_turns_setting(raw: Option<&str>) -> u32 {
    raw.map(str::trim).filter(|s| !s.is_empty()).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0)
}

/// 直前 K ターン逐語の K を更新する。あらすじの待ち時間 (`set_summary_timeout`) と同じ流儀 —
/// 独立した command・`0` は空を書いて harness の既定へ戻す・プロセス env にも即時反映
/// (次のターンから効く: 下げた直後の受理ターンで古い分がリングから落ちる)。
#[tauri::command]
pub(crate) fn set_recent_turns(app: tauri::AppHandle, turns: u32) -> Result<(), String> {
    let key = harness::env_name("RECENT_TURNS");
    let v = if turns == 0 {
        String::new()
    } else {
        turns.min(harness::RECENT_NARRATIONS_MAX as u32).to_string()
    };
    std::env::set_var(&key, &v);
    persist_config(&app, &[(key, v)]).map(|_| ())
}

/// 現在のあらすじ要約用設定を返す。設定「AIモデル」タブの初期値。
#[tauri::command]
pub(crate) fn get_summary_llm_config() -> SummaryLlmConfigView {
    let opt = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let base_url = opt("SUMMARY_LLM_BASE_URL");
    let model = opt("SUMMARY_LLM_MODEL");
    SummaryLlmConfigView {
        enabled: base_url.is_some() || model.is_some(),
        base_url: base_url.unwrap_or_default(),
        model: model.unwrap_or_default(),
        api_key: std::env::var("SUMMARY_LLM_API_KEY").unwrap_or_default(),
        timeout_secs: opt("SUMMARY_LLM_TIMEOUT_SECS")
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(0),
    }
}

/// 要約 1 回のタイムアウトを更新する。**プロファイル選択とは別の command** にしてある —
/// 一方を保存したときにもう一方を巻き添えで消さないため (「GM と同じ」に戻す保存は
/// `set_summary_llm_config` が全欄を空にするので、同じ command に相乗りさせると
/// タイムアウトの指定が黙って失われる)。spec 26 の「写像を凍結する」と同じ線引き。
///
/// `secs == 0` は**未設定**として空を書く = harness の既定 ([`harness::SYNOPSIS_TIMEOUT_SECS`])
/// へ戻る。上限は設けない (待つと決めるのはプレイヤー) が、UI は「その秒数だけターンが
/// 止まりうる」ことを表示する — あらすじ圧縮は今も `play_turn` を塞ぐ同期処理。
#[tauri::command]
pub(crate) fn set_summary_timeout(app: tauri::AppHandle, secs: u64) -> Result<(), String> {
    let v = if secs == 0 { String::new() } else { secs.to_string() };
    std::env::set_var("SUMMARY_LLM_TIMEOUT_SECS", &v);
    persist_config(&app, &[("SUMMARY_LLM_TIMEOUT_SECS".to_string(), v)]).map(|_| ())
}

/// あらすじ要約用 LLM 設定を更新する (`set_llm_config` と同経路 = プロセス env 即時 +
/// app_data/.env 永続)。**全て空 = 無効化** (GM と同じ client 共用へ戻す —
/// 空値は summary_from_env が未設定として filter する)。次の new_game/resume から効く。
#[tauri::command]
pub(crate) fn set_summary_llm_config(
    app: tauri::AppHandle,
    base_url: String,
    model: String,
    api_key: String,
) -> Result<(), String> {
    set_profile_llm_config(&app, "SUMMARY", base_url, model, api_key)
}

/// AI 編集用 LLM 設定 (`EDITOR_LLM_*`、spec 29 決定 10) の view。あらすじ用と同じ
/// 「base_url か model のどちらかが設定されていれば有効」判定 (`editor_from_env` と同基準)。
/// API キーは返さない (画面はプロファイル名で選ぶだけで、生の鍵を表示する欄が無い)。
#[derive(Serialize)]
pub(crate) struct ProfileLlmConfigView {
    pub(crate) base_url: String,
    pub(crate) model: String,
    pub(crate) enabled: bool,
}

/// 現在の AI 編集用設定を返す。設定「AIモデル」タブが、localStorage の選択と `.env` の
/// 実体 (Phase E までは手書きしか経路が無かった) を突き合わせるために読む。
#[tauri::command]
pub(crate) fn get_editor_llm_config() -> ProfileLlmConfigView {
    let opt = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let base_url = opt("EDITOR_LLM_BASE_URL");
    let model = opt("EDITOR_LLM_MODEL");
    ProfileLlmConfigView {
        enabled: base_url.is_some() || model.is_some(),
        base_url: base_url.unwrap_or_default(),
        model: model.unwrap_or_default(),
    }
}

/// AI 編集用 LLM 設定を更新する。あらすじ用と同じ機構 (`{prefix}_LLM_*` の 3 欄・全て空 =
/// GM と同じ)。`edit_assist_run` は呼び出しのたびに env を読むので**次の実行から効く**
/// (あらすじの「次の新しいゲームから」より即時)。
#[tauri::command]
pub(crate) fn set_editor_llm_config(
    app: tauri::AppHandle,
    base_url: String,
    model: String,
    api_key: String,
) -> Result<(), String> {
    set_profile_llm_config(&app, "EDITOR", base_url, model, api_key)
}

/// `{prefix}_LLM_{BASE_URL,MODEL,API_KEY}` の 3 欄だけを返す純関数。書く列を一箇所に固定する
/// = SUMMARY と EDITOR が互いの欄や `SUMMARY_LLM_TIMEOUT_SECS` に触らないことの根拠。
pub(crate) fn profile_env_updates(prefix: &str, base_url: String, model: String, api_key: String) -> Vec<(String, String)> {
    vec![
        (format!("{prefix}_LLM_BASE_URL"), base_url),
        (format!("{prefix}_LLM_MODEL"), model),
        (format!("{prefix}_LLM_API_KEY"), api_key),
    ]
}

/// プロファイル別 LLM 設定の書き込み実体 (プロセス env 即時 + 永続化。鍵は OS の資格情報ストア・他は app_data/.env = spec 34)。
pub(crate) fn set_profile_llm_config(
    app: &tauri::AppHandle,
    prefix: &str,
    base_url: String,
    model: String,
    api_key: String,
) -> Result<(), String> {
    let updates = profile_env_updates(prefix, base_url, model, api_key);
    for (k, v) in &updates {
        std::env::set_var(k, v);
    }
    persist_config(app, &updates).map(|_| ())
}

/// env フラグの truthy 判定 (harness::prompt::is_truthy と同基準)。`1`/`true`/`yes`/`on`。
pub(crate) fn env_is_truthy(v: &str) -> bool {
    matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

/// 開発者モード (LOREKEEL_DEV_MODE) が有効か。設定「開発者」タブの初期値。
/// 有効時は run_turn が GM に「テストプレイ中・`<meta: ...>` でメタ質問を受ける」旨を刷り込む。
#[tauri::command]
pub(crate) fn get_dev_mode() -> bool {
    harness::env_var("DEV_MODE").map(|v| env_is_truthy(&v)).unwrap_or(false)
}

/// 開発者モードを切り替える: プロセス env を即時差し替え (次の play_turn の run_turn が拾う) +
/// `app_data_dir/.env` へ永続化 (set_llm_config と同経路・#46 と同流儀=GUI 保存値が唯一の真実)。
#[tauri::command]
pub(crate) fn set_dev_mode(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    let v = if enabled { "true" } else { "false" };
    std::env::set_var(harness::env_name("DEV_MODE"), v);
    persist_config(&app, &[(harness::env_name("DEV_MODE"), v.to_string())]).map(|_| ())
}

/// Jev (一貫性検査 = spec 32) の鍵の view。設定「開発者」タブの初期値。
/// 他の API キー欄 (`get_summary_llm_config` の api_key) と同じく値を返す — 画面は password 欄で伏せる。
#[derive(Serialize)]
pub(crate) struct JevConfigView {
    pub(crate) account_id: String,
    pub(crate) api_token: String,
}

#[tauri::command]
pub(crate) fn get_jev_config() -> JevConfigView {
    JevConfigView {
        account_id: std::env::var("JEV_ACCOUNT_ID").unwrap_or_default(),
        api_token: std::env::var("JEV_API_TOKEN").unwrap_or_default(),
    }
}

/// Jev の鍵を書く欄を固定する純関数 (前後の空白は落とす = 貼り付けの改行で鍵が壊れない)。
/// **この 2 キーだけ**を書く — 開発者モードの ON/OFF (`LOREKEEL_DEV_MODE`) には触らない。
/// 検査が動くのは「開発者モード ON かつ 2 つとも非空」のときだけで、判定は従来どおり
/// 呼び出し側 (`play_turn` の `dev_mode_enabled` + `JevClient::from_env`) が持つ。
pub(crate) fn jev_env_updates(account_id: &str, api_token: &str) -> Vec<(String, String)> {
    vec![
        ("JEV_ACCOUNT_ID".to_string(), account_id.trim().to_string()),
        ("JEV_API_TOKEN".to_string(), api_token.trim().to_string()),
    ]
}

/// Jev の鍵を保存する (プロセス env 即時 + 永続化 = 開発者モードと同じ経路)。spec 34: `JEV_API_TOKEN` は
/// OS の資格情報ストアへ、`JEV_ACCOUNT_ID` (識別子で秘密ではない) は app_data/.env へ振り分けられる。
/// `JevClient::from_env` は毎ターン env を読むので**次のターンから効く**。空で保存すれば無効。
#[tauri::command]
pub(crate) fn set_jev_config(app: tauri::AppHandle, account_id: String, api_token: String) -> Result<(), String> {
    let updates = jev_env_updates(&account_id, &api_token);
    for (k, v) in &updates {
        std::env::set_var(k, v);
    }
    persist_config(&app, &updates).map(|_| ())
}

/// UI 設定ミラーの置き場: `app_data_dir/settings.json` (.env/saves/logs と同じ per-user)。
/// localStorage (`kataribe.*`) の耐久コピー — WebView プロファイル消失 (identifier 変更・
/// 破損) からの復元用。正本は localStorage のまま (読み取り経路は不変)。
pub(crate) fn ui_settings_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("settings.json"))
}

/// 保存済みの UI 設定スナップショットを返す (不在・壊れは None)。frontend が起動時に呼び、
/// localStorage が空 (新プロファイル) のときだけ復元する。
#[tauri::command]
pub(crate) fn load_ui_settings(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let path = ui_settings_path(&app).ok_or_else(|| "app_data_dir を解決できない".to_string())?;
    Ok(settings_store::read_valid(&path))
}

/// UI 設定スナップショットを保存する (検証 → tmp→rename の原子書き込み)。frontend の
/// write-through ミラー (localStorage 変更の debounce 後) が呼ぶ。
#[tauri::command]
pub(crate) fn save_ui_settings(app: tauri::AppHandle, json: String) -> Result<(), String> {
    settings_store::validate(&json)?;
    let path = ui_settings_path(&app).ok_or_else(|| "app_data_dir を解決できない".to_string())?;
    settings_store::write_atomic(&path, &json)
}

/// 登録モデルの鍵を取り寄せる (spec 34)。設定ダイアログを開いたときに呼ぶ。ストアに無い id は含めない。
#[tauri::command]
pub(crate) fn get_profile_secrets(ids: Vec<String>) -> Result<std::collections::BTreeMap<String, String>, String> {
    secret_store::get_profile_secrets(&secret_store::KeyringStore::new(), &ids)
}

/// 登録モデルの鍵を保存する (空は削除)。失敗したら Err — frontend は localStorage への退避に切り替える。
#[derive(Deserialize)]
pub(crate) struct ProfileSecret {
    pub(crate) id: String,
    pub(crate) key: String,
}

#[tauri::command]
pub(crate) fn set_profile_secrets(entries: Vec<ProfileSecret>) -> Result<(), String> {
    let pairs: Vec<(String, String)> = entries.into_iter().map(|e| (e.id, e.key)).collect();
    secret_store::set_profile_secrets(&secret_store::KeyringStore::new(), &pairs)
}

#[tauri::command]
pub(crate) fn delete_profile_secrets(ids: Vec<String>) -> Result<(), String> {
    secret_store::delete_profile_secrets(&secret_store::KeyringStore::new(), &ids)
}

/// 鍵の保存状態 (spec 34)。`fallback_keys` = 資格情報ストアが使えず `.env` に平文で退避している鍵。
/// **真実は `.env` から数える** (状態を別に持つと file とずれる)。
#[derive(Serialize)]
pub(crate) struct SecretStoreStatus {
    pub(crate) fallback_keys: Vec<String>,
}

#[tauri::command]
pub(crate) fn secret_store_status(app: tauri::AppHandle) -> SecretStoreStatus {
    let fallback_keys = config_env_path(&app).map(|p| secret_store::fallback_keys(&p)).unwrap_or_default();
    SecretStoreStatus { fallback_keys }
}

/// 保存した API キーをすべて消す (spec 34)。6 つの env 鍵 + 渡された登録モデルの鍵を
/// ストアから消し、プロセス env を空にし、`.env` に空行を書く (退避していた平文もこれで消える)。
#[tauri::command]
pub(crate) fn delete_all_secrets(app: tauri::AppHandle, profile_ids: Vec<String>) -> Result<(), String> {
    let updates: Vec<(String, String)> =
        secret_store::SECRET_ENV_KEYS.iter().map(|k| (k.to_string(), String::new())).collect();
    for (k, _) in &updates {
        std::env::set_var(k, "");
    }
    let warnings = persist_config(&app, &updates)?;
    secret_store::delete_profile_secrets(&secret_store::KeyringStore::new(), &profile_ids)?;
    if warnings.is_empty() {
        Ok(())
    } else {
        Err(warnings.join(" / "))
    }
}

/// `.env` の書き込みの唯一の出口 (spec 34)。鍵は OS の資格情報ストアへ、鍵以外は `.env` へ
/// 振り分ける ([`secret_store::persist_env`])。返り値は警告 (ストアが使えず `.env` へ退避した鍵)。
/// **警告は必ず stderr にも出す** — 返り値を捨てる command があるので、ここで黙らせない
/// (failures #98 の一族)。画面側の真実は `secret_store_status` が `.env` から数える。
pub(crate) fn persist_config(app: &tauri::AppHandle, updates: &[(String, String)]) -> Result<Vec<String>, String> {
    let path = config_env_path(app).ok_or_else(|| "app_data_dir を解決できない".to_string())?;
    let warnings = secret_store::persist_env(&secret_store::KeyringStore::new(), &path, updates)
        .map_err(|e| format!(".env の保存に失敗: {e}"))?;
    for w in &warnings {
        eprintln!("[secret_store] {w}");
    }
    Ok(warnings)
}

/// `.env` の指定キーを upsert する (テスト用。production の書き込みは [`persist_config`] を通す)。
#[cfg(test)]
pub(crate) fn upsert_env(path: &std::path::Path, updates: &[(String, String)]) -> std::io::Result<()> {
    secret_store::rewrite_env(path, updates, &[])
}

#[cfg(test)]
mod tests {
    /// Jev の鍵の保存 (設定「開発者」タブ、2026-09-23): 書くのは JEV_ACCOUNT_ID / JEV_API_TOKEN の
    /// **2 つだけ**で、開発者モードの ON/OFF や LLM の鍵を巻き添えにしない (有効条件は
    /// 「開発者モード ON かつ鍵あり」のまま = ここでは dev mode を書かない)。貼り付けの空白は落とす。
    #[test]
    fn jev_config_writes_only_its_two_keys_and_keeps_the_rest() {
        use super::{jev_env_updates, upsert_env};

        let u = jev_env_updates("  acct123 \n", "\ttok_abc  ");
        assert_eq!(
            u,
            vec![
                ("JEV_ACCOUNT_ID".to_string(), "acct123".to_string()),
                ("JEV_API_TOKEN".to_string(), "tok_abc".to_string()),
            ]
        );

        let dir = std::env::temp_dir().join(format!("lorekeel_jev_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".env");
        std::fs::write(&path, "LLM_API_KEY=k\nLOREKEEL_DEV_MODE=false\nJEV_ACCOUNT_ID=old\n").unwrap();
        upsert_env(&path, &u).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("LLM_API_KEY=k"), "他の鍵を壊さない: {text}");
        assert!(text.contains("LOREKEEL_DEV_MODE=false"), "開発者モードには触らない: {text}");
        assert!(text.contains("JEV_ACCOUNT_ID=acct123") && !text.contains("JEV_ACCOUNT_ID=old"), "{text}");
        assert!(text.contains("JEV_API_TOKEN=tok_abc"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 【直前 K ターン逐語の設定 (2026-09-13)】表示用の解釈は「選んだ値をそのまま」、未設定は 0。
    /// 実効値は harness 側 (既定 3・上限 20) — 同じ入力で二つの解釈が食い違わないことを対で固定。
    #[test]
    fn recent_turns_setting_shows_chosen_value_and_zero_when_unset() {
        use super::recent_turns_setting;
        assert_eq!(recent_turns_setting(None), 0);
        assert_eq!(recent_turns_setting(Some("")), 0);
        assert_eq!(recent_turns_setting(Some("x")), 0);
        assert_eq!(recent_turns_setting(Some(" 5 ")), 5);
        assert_eq!(harness::parse_recent_turns(Some(" 5 ")), 5);
        assert_eq!(harness::parse_recent_turns(None), harness::RECENT_NARRATIONS_DEFAULT);
        assert_eq!(harness::parse_recent_turns(Some("")), harness::RECENT_NARRATIONS_DEFAULT, "0 = 空 = 既定");
    }

    /// 【要約タイムアウトの独立性 (2026-09-01)】あらすじの待ち時間 (`SUMMARY_LLM_TIMEOUT_SECS`) を
    /// プロファイル選択 (`set_summary_llm_config`) と**別の command** に分けた理由の固定。
    ///
    /// 「GM と同じ」に戻す保存は base_url / model / api_key を**全部空**で書くので、同じ command に
    /// 相乗りさせるとタイムアウトの指定が巻き添えで消える (画面には何も出ず、次の長い章で
    /// また 60 秒で落ちるまで気づけない沈黙の後退)。`upsert_env` が触るのは渡したキーだけ、を
    /// 両向きで固定する。あわせて **0 = 空 = harness の既定** (既定値を app 側に焼かない) も。
    #[test]
    fn summary_timeout_and_profile_do_not_clobber_each_other() {
        use super::upsert_env;
        let dir = std::env::temp_dir().join(format!("lorekeel_env_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".env");
        let _ = std::fs::remove_file(&path);

        // ① タイムアウトを 300 秒に。
        upsert_env(&path, &[("SUMMARY_LLM_TIMEOUT_SECS".into(), "300".into())]).unwrap();
        // ② そのあと「GM と同じ」= プロファイル 3 欄を空で保存 (set_summary_llm_config と同じ列)。
        upsert_env(
            &path,
            &[
                ("SUMMARY_LLM_BASE_URL".into(), String::new()),
                ("SUMMARY_LLM_MODEL".into(), String::new()),
                ("SUMMARY_LLM_API_KEY".into(), String::new()),
            ],
        )
        .unwrap();
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(body.contains("SUMMARY_LLM_TIMEOUT_SECS=300"), "待ち時間が巻き添えで消えない: {body}");

        // ③ 逆向き: 待ち時間を既定へ戻しても (0 = 空)、プロファイル欄は触らない。
        upsert_env(&path, &[("SUMMARY_LLM_MODEL".into(), "cheap-model".into())]).unwrap();
        upsert_env(&path, &[("SUMMARY_LLM_TIMEOUT_SECS".into(), String::new())]).unwrap();
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(body.contains("SUMMARY_LLM_MODEL=cheap-model"), "モデルが巻き添えで消えない: {body}");
        assert!(
            body.contains("SUMMARY_LLM_TIMEOUT_SECS=
") || body.trim_end().ends_with("SUMMARY_LLM_TIMEOUT_SECS="),
            "0 は空を書く (= harness の既定 SYNOPSIS_TIMEOUT_SECS へ戻る。app 側に既定値を焼かない): {body}"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// 【AI 編集用プロファイルの独立性 (2026-09-07)】`EDITOR_LLM_*` の GUI 化はあらすじ用と
    /// 同じ書き込み実体を通るので、書く列が prefix の 3 欄だけであること = SUMMARY 側の 3 欄と
    /// `SUMMARY_LLM_TIMEOUT_SECS` に触らないことを、純関数 `profile_env_updates` と実ファイルの
    /// 両方で固定する。片方を「GM と同じ」(全欄空) に戻してももう片方は残る。
    #[test]
    fn editor_and_summary_profiles_do_not_clobber_each_other() {
        use super::{profile_env_updates, upsert_env};
        let ed = profile_env_updates("EDITOR", "https://x/v1".into(), "m".into(), "k".into());
        let keys: Vec<&str> = ed.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["EDITOR_LLM_BASE_URL", "EDITOR_LLM_MODEL", "EDITOR_LLM_API_KEY"]);

        let dir = std::env::temp_dir().join(format!("lorekeel_env_editor_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".env");
        let _ = std::fs::remove_file(&path);
        upsert_env(&path, &[("SUMMARY_LLM_TIMEOUT_SECS".into(), "300".into())]).unwrap();
        upsert_env(&path, &profile_env_updates("SUMMARY", "".into(), "cheap".into(), "".into())).unwrap();
        upsert_env(&path, &ed).unwrap();
        // 編集用を「GM と同じ」へ戻す = 3 欄空。あらすじ側と待ち時間は無傷。
        upsert_env(&path, &profile_env_updates("EDITOR", "".into(), "".into(), "".into())).unwrap();
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(body.contains("SUMMARY_LLM_MODEL=cheap"), "{body}");
        assert!(body.contains("SUMMARY_LLM_TIMEOUT_SECS=300"), "{body}");
        assert!(!body.contains("EDITOR_LLM_MODEL=m"), "{body}");
        let _ = std::fs::remove_file(&path);
    }

    /// 【思考の深さと出力上限 — 保存前の検め】不正値を .env に書くと `LlmConfig::from_env` が
    /// Config エラーになり、**設定できたのにゲームが始められない**という形で跳ね返る。
    /// 設定 UI から自分の首を絞められる経路を作らないための門番。語彙は llm_client の
    /// parser に委ねているので、あちらに値が増えればここも自動で通る (表を写さない)。
    #[test]
    fn llm_tuning_is_validated_before_it_reaches_the_env_file() {
        // 空 = 未設定 (env_opt が空を None に落とすので「送らない」を表せる)。
        assert!(super::validate_llm_tuning("", "").is_ok(), "両方とも未設定は通る");
        assert!(super::validate_llm_tuning("  ", " ").is_ok(), "空白だけも未設定");
        for ok in ["low", "medium", "high", "xhigh", "max", "HIGH", " x-high "] {
            assert!(super::validate_llm_tuning(ok, "").is_ok(), "{ok} は llm_client の語彙");
        }
        assert!(super::validate_llm_tuning("", "16000").is_ok(), "上限は正の整数");

        // 不正値は**書く前に**弾く。
        assert!(super::validate_llm_tuning("ultra", "").is_err(), "語彙に無い深さ");
        assert!(super::validate_llm_tuning("", "0").is_err(), "上限 0 は何も生成できない");
        assert!(super::validate_llm_tuning("", "-1").is_err(), "負の上限");
        assert!(super::validate_llm_tuning("", "16k").is_err(), "整数でない上限");

        // 文言は次の一手を含む (何が受理されるかを言う)。
        let msg = super::validate_llm_tuning("ultra", "").unwrap_err();
        assert!(msg.contains("low") && msg.contains("max"), "受理される語彙を名指す: {msg}");
    }

    /// 【failures #98 の一族 — 守りが人に届いていなかった】`LlmConfig::warnings` は spec 12
    /// Phase B から在るのに **production から一度も呼ばれておらず**、テストだけが触っていた。
    /// 設定 UI から effort を選べるようにする以上、「思考が本文を食い潰す」「effort と
    /// temperature の併用は 400」は保存した本人に届かなければ意味がない。
    #[test]
    fn effort_warnings_have_a_production_caller() {
        let src = include_str!("config.rs");
        assert!(
            src.contains("c.warnings()"),
            "set_llm_config が LlmConfig::warnings を呼んで返すこと (呼ばなければ守りは誰にも届かない)"
        );
        // 警告そのものの中身は llm_client 側の PoC が固めている (ここは配線の表明)。
        let cfg = llm_client::LlmConfig::new("https://api.anthropic.com", "k", "claude-opus-5");
        assert!(cfg.warnings().is_empty(), "effort 未設定なら無音");
    }
}
