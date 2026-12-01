//! 利用量 (spec 30) — 役割別の集計・`usage.jsonl` への追記・単価表の取り込み。

use std::path::{Path, PathBuf};

use llm_client::{ImageLedger, LlmLedger, LoggedUsageEvent, UsageEvent, UsageSink};
use serde::{Deserialize, Serialize};

use crate::image_gen;

/// spec 30 Phase B/C: 利用量の app 側の置き場 = **sink そのもの**。全イベント (LLM は client の
/// 記録点、画像は `generate_image`) がここへ来て、①役割別に累計 ②jsonl へ 1 イベント 1 行追記する。
/// client 内の `LlmLedger` は GM のスナップショットとして残るが、editor / image_prompt の client は
/// 呼び出しごとに生成・破棄されるので、**役割別の累計は client の外 (ここ) にしか置けない**。
/// セッション単位・揮発 (`new_game` / `restore_session` でリセット。jsonl は追記なので消えない)。
/// std の Mutex = 記録は同期で await を跨がない。
#[derive(Default)]
pub(crate) struct UsageState {
    pub(crate) inner: std::sync::Arc<UsageInner>,
}

#[derive(Default)]
pub(crate) struct UsageInner {
    pub(crate) llm: std::sync::Mutex<std::collections::BTreeMap<String, RoleUsage>>,
    pub(crate) image: std::sync::Mutex<ImageLedger>,
    /// jsonl の置き場 (`app_data/logs/usage.jsonl` 固定、setup で入る)。None なら書かない (テスト)。
    pub(crate) log_path: std::sync::Mutex<Option<PathBuf>>,
}

#[derive(Clone, Default, Serialize)]
pub(crate) struct RoleUsage {
    /// 最後に見たモデル id (役割の client はセッション内で 1 モデル)。
    pub(crate) model_id: String,
    pub(crate) ledger: LlmLedger,
}

/// `usage_snapshot` の返り (契約 `UsageMeter.display`)。
#[derive(Serialize)]
pub(crate) struct UsageSnapshotView {
    pub(crate) llm: Vec<RoleUsageView>,
    /// 全役割の `absorb` (タイトルバーのバッジ hover)。
    pub(crate) total: LlmLedger,
    pub(crate) image: ImageLedger,
}

#[derive(Serialize)]
pub(crate) struct RoleUsageView {
    pub(crate) role: String,
    pub(crate) model_id: String,
    pub(crate) ledger: LlmLedger,
}

impl UsageInner {
    /// 1 イベントを累計へ足し、jsonl へ 1 行追記する。ロックは累計の更新の間だけ。
    pub(crate) fn ingest(&self, e: &UsageEvent) {
        match e {
            UsageEvent::Llm { role, model_id, usage } => {
                if let Ok(mut g) = self.llm.lock() {
                    let r = g.entry(role.clone()).or_default();
                    r.model_id = model_id.clone();
                    r.ledger.record(usage);
                }
            }
            UsageEvent::Image { count, prompt_tokens, completion_tokens, elapsed_sec, .. } => {
                if let Ok(mut g) = self.image.lock() {
                    g.record(*count, *prompt_tokens, *completion_tokens, *elapsed_sec);
                }
            }
            UsageEvent::Search { .. } => {} // 予約 (v1 では来ない)
        }
        let path = self.log_path.lock().ok().and_then(|g| g.clone());
        if let Some(path) = path {
            if let Err(err) = append_usage_line(&path, e) {
                // 計器の失敗でプレイを止めない。ただし黙らない (failures #98 の棚卸しと同じ線 —
                // 毎イベント出るので、ここは stderr で足りる: 直せる人は dev で見る)。
                eprintln!("[usage] jsonl の追記に失敗: {err}");
            }
        }
    }
}

/// `LoggedUsageEvent` を 1 行追記する (spec 30 決定 2)。時刻はここで打つ (unix ミリ秒)。
pub(crate) fn append_usage_line(path: &Path, e: &UsageEvent) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let t_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let row = LoggedUsageEvent { t_ms, event: e.clone() };
    let mut line = serde_json::to_string(&row).map_err(std::io::Error::other)?;
    line.push('\n');
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    f.write_all(line.as_bytes())
}

impl UsageState {
    /// client に配る受け口 (1 本を全 client で共有)。
    pub(crate) fn sink(&self) -> UsageSink {
        let inner = self.inner.clone();
        std::sync::Arc::new(move |e: &UsageEvent| inner.ingest(e))
    }

    pub(crate) fn set_log_path(&self, p: PathBuf) {
        if let Ok(mut g) = self.inner.log_path.lock() {
            *g = Some(p);
        }
    }

    /// 新セッション: 累計だけ消す (jsonl と置き場は残る)。
    pub(crate) fn reset_session(&self) {
        if let Ok(mut g) = self.inner.llm.lock() {
            g.clear();
        }
        if let Ok(mut g) = self.inner.image.lock() {
            *g = ImageLedger::default();
        }
    }

    /// 1 枚ぶんを `Image` イベントとして流す。世代不一致で絵を捨てる場合でも課金は起きているので、
    /// 呼び出し側は捨てる判定の**前**に記録する。
    pub(crate) fn record_image(&self, provider: &str, u: &image_gen::ImageUsage) {
        self.inner.ingest(&UsageEvent::Image {
            role: "illustration".into(),
            provider: provider.into(),
            count: u.count,
            prompt_tokens: u.prompt_tokens,
            completion_tokens: u.completion_tokens,
            elapsed_sec: Some(u.elapsed_sec),
        });
    }

    pub(crate) fn snapshot(&self) -> UsageSnapshotView {
        let llm: Vec<RoleUsageView> = self
            .inner
            .llm
            .lock()
            .map(|g| {
                g.iter()
                    .map(|(role, r)| RoleUsageView { role: role.clone(), model_id: r.model_id.clone(), ledger: r.ledger.clone() })
                    .collect()
            })
            .unwrap_or_default();
        let mut total = LlmLedger::default();
        for r in &llm {
            total.absorb(&r.ledger);
        }
        let image = self.inner.image.lock().map(|g| g.clone()).unwrap_or_default();
        UsageSnapshotView { llm, total, image }
    }
}

/// このセッションの利用量 (spec 30 Phase C)。設定 > AIモデル タブの表とタイトルバーのバッジ hover。
#[tauri::command]
pub(crate) fn usage_snapshot(usage: tauri::State<'_, UsageState>) -> UsageSnapshotView {
    usage.snapshot()
}

/// spec 30 追補 (2026-09-13 ユーザー要望「コンテキスト長や単価表は prices.json から取得できる。
/// モデルに自動で割り当てられるか」): 価格表の 1 行。litellm 由来の
/// `https://betyourluck.github.io/prices.json` の形 (`key` + USD/100 万トークン + 任意欄)。
/// 知らない欄 (cache_write 等) は読み捨てる。**照合と欄埋めは frontend の純関数** (`prices.ts`) —
/// backend は取ってきて形を検めるだけ (CSP の connect-src が localhost 限定なので WebView からは
/// 直接叩けない = 画像生成・書庫と同じ理由でここに居る)。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct PriceEntry {
    pub(crate) key: String,
    #[serde(default)]
    pub(crate) max_input_tokens: Option<u64>,
    pub(crate) input_per_mtok: f64,
    pub(crate) output_per_mtok: f64,
    #[serde(default)]
    pub(crate) cache_read_per_mtok: Option<f64>,
}

/// 価格表全体。`version` はこの形式の版 (今は 1 だけを受ける — 版が上がって欄の意味が変わった表を
/// 黙って読むと**間違った金額**が登録に入る = 裁定 1 の「無いより悪い」側なので拒む)。
#[derive(Serialize, Deserialize, Debug)]
pub(crate) struct PriceTable {
    #[serde(default)]
    pub(crate) version: u32,
    /// 表の取得日 (表示用。「いつの価格か」を必ず添える)。
    #[serde(default)]
    pub(crate) fetched: String,
    pub(crate) models: Vec<PriceEntry>,
}

/// 価格表の本文 → `PriceTable` (純関数 = PoC の対象)。
pub(crate) fn parse_price_table(text: &str) -> Result<PriceTable, String> {
    // 二段で読む (#93 と同じ理由): 型付きで一度に読むと、構文の壊れが「string "key" は
    // PriceEntry ではない」のような型の文言に化けて、どこが壊れているか分からない。素の Value と
    // しても読めなければ詰まりは構文なので、そちらの行番号つき文言を出す (実例 2026-09-13: 手で足した
    // 行の `{` 抜けと `922,000` = 表を保守する人が直す場所を名指しできないと直せない)。
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("価格表の JSON が壊れています: {e}"))?;
    let t: PriceTable = serde_json::from_value(value).map_err(|e| format!("価格表の形式が読めません: {e}"))?;
    if t.version != 1 {
        return Err(format!("価格表の版 {} には対応していません (対応: 1)", t.version));
    }
    if t.models.iter().any(|m| {
        m.key.trim().is_empty()
            || !m.input_per_mtok.is_finite()
            || !m.output_per_mtok.is_finite()
            || m.input_per_mtok < 0.0
            || m.output_per_mtok < 0.0
            || m.cache_read_per_mtok.is_some_and(|c| !c.is_finite() || c < 0.0)
    }) {
        return Err("価格表に不正な行があります (空のキー・負や非数の単価)".to_string());
    }
    Ok(t)
}

/// 価格表の取得上限 (バイト)。1,700 行で 240KB なので 8MB は十分な余裕 = 巨大な応答で固まらない保険。
pub(crate) const PRICE_TABLE_MAX_BYTES: usize = 8 * 1024 * 1024;

/// 価格表を取ってくる (spec 30 追補)。URL はユーザー設定 (既定は betyourluck.github.io) —
/// **押したときだけ** (opt-in)。取った表は frontend が照合して単価 3 欄とコンテキスト長を
/// **フォームに埋めるだけ**で、保存は従来の「保存 + 登録モデルを更新」を通る (黙って書かない)。
#[tauri::command]
pub(crate) async fn fetch_price_table(url: String) -> Result<PriceTable, String> {
    let u = url.trim().to_string();
    if !(u.starts_with("http://") || u.starts_with("https://")) {
        return Err("価格表の URL は http:// または https:// で始めてください".to_string());
    }
    let res = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .connect_timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("HTTP クライアントの初期化に失敗: {e}"))?
        .get(&u)
        .send()
        .await
        .map_err(|e| format!("価格表に接続できません: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("価格表の取得に失敗しました: {}", res.status()));
    }
    if res.content_length().is_some_and(|n| n as usize > PRICE_TABLE_MAX_BYTES) {
        return Err("価格表が大きすぎます (8MB 超)".to_string());
    }
    let bytes = res.bytes().await.map_err(|e| format!("価格表の読み込みに失敗: {e}"))?;
    if bytes.len() > PRICE_TABLE_MAX_BYTES {
        return Err("価格表が大きすぎます (8MB 超)".to_string());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "価格表が UTF-8 ではありません".to_string())?;
    parse_price_table(text)
}

#[cfg(test)]
mod tests {
    /// 【価格表の読み (spec 30 追補 2026-09-13)】prices.json は litellm 由来で欄が行ごとに揃わない —
    /// `max_input_tokens` と `cache_read_per_mtok` は無い行がある (実表 1,732 行中キャッシュ読みは 490 行)。
    /// 無い欄は None で通し、知らない欄 (cache_write) は捨て、**版が違う表・負や非数の単価は拒む**
    /// (黙って読むと間違った金額が登録に入る = 裁定 1 の「無いより悪い」側)。
    #[test]
    fn price_table_parses_optional_fields_and_rejects_bad_tables() {
        use super::parse_price_table;
        let good = r#"{"_notice":"x","version":1,"fetched":"2026-08-20","models":[
            {"key":"claude-opus-4-8","max_input_tokens":1000000,"input_per_mtok":5.0,"output_per_mtok":25.0,"cache_read_per_mtok":0.5,"cache_write_per_mtok":6.25},
            {"key":"grok-4.3","input_per_mtok":1.25,"output_per_mtok":2.5}
        ]}"#;
        let t = parse_price_table(good).unwrap();
        assert_eq!(t.fetched, "2026-08-20");
        assert_eq!(t.models.len(), 2);
        assert_eq!(t.models[0].max_input_tokens, Some(1_000_000));
        assert_eq!(t.models[0].cache_read_per_mtok, Some(0.5));
        assert_eq!(t.models[1].max_input_tokens, None);
        assert_eq!(t.models[1].cache_read_per_mtok, None);
        // 版違いは拒む (欄の意味が変わった表を黙って読まない)
        assert!(parse_price_table(r#"{"version":2,"models":[]}"#).unwrap_err().contains("版 2"));
        // 負の単価・空のキーは拒む
        assert!(parse_price_table(r#"{"version":1,"models":[{"key":"m","input_per_mtok":-1,"output_per_mtok":1}]}"#).is_err());
        assert!(parse_price_table(r#"{"version":1,"models":[{"key":" ","input_per_mtok":1,"output_per_mtok":1}]}"#).is_err());
        // 形が違う (models が無い) 本文は読めないと言う
        assert!(parse_price_table(r#"{"version":1}"#).unwrap_err().contains("形式"));
        // 構文の壊れ (実例: 手で足した行の `{` 抜け) は「壊れている」+ 行番号で言う — 型付きで一度に
        // 読むと `invalid type: string "key", expected struct PriceEntry` に化けて直す場所が分からない
        let broken = "{\"version\":1,\"models\":[
{\"key\":\"a\",\"input_per_mtok\":1,\"output_per_mtok\":1},
\"key\":\"b\",
\"input_per_mtok\":1}]}";
        let e = parse_price_table(broken).unwrap_err();
        assert!(e.contains("壊れています") && e.contains("line 3"), "{e}");
    }

    /// 【spec 30 Phase B/C】`UsageState` は sink そのもの — LLM のイベントは役割別に累計、画像は
    /// `ImageLedger`、どちらも jsonl へ 1 イベント 1 行 (`t_ms` + `kind`、本文欄なし)。新セッションで
    /// 累計だけ消え、jsonl と置き場は残る。合計は全役割の `absorb`。
    #[test]
    fn usage_state_aggregates_by_role_appends_jsonl_and_resets_per_session() {
        use super::{image_gen, ImageLedger, LlmLedger, UsageEvent};
        let dir = std::env::temp_dir().join(format!("lorekeel_usage_{}", std::process::id()));
        let path = dir.join("logs").join("usage.jsonl");
        let _ = std::fs::remove_dir_all(&dir);
        let st = super::UsageState::default();
        st.set_log_path(path.clone());
        let sink = st.sink();
        let u = |p: u64, c: u64| llm_client::Usage { prompt: p, completion: c, cache_read: 0, cost_usd: None };
        sink(&UsageEvent::Llm { role: "gm".into(), model_id: "m1".into(), usage: u(1000, 100) });
        sink(&UsageEvent::Llm { role: "gm".into(), model_id: "m1".into(), usage: u(1200, 50) });
        sink(&UsageEvent::Llm { role: "editor".into(), model_id: "m2".into(), usage: u(300, 30) });
        st.record_image("openai", &image_gen::ImageUsage { count: 1, prompt_tokens: Some(272), completion_tokens: Some(1056), elapsed_sec: 24.8 });
        st.record_image("comfy", &image_gen::ImageUsage { count: 1, prompt_tokens: None, completion_tokens: None, elapsed_sec: 12.0 });

        let snap = st.snapshot();
        let roles: Vec<(&str, &str, u64, u64)> =
            snap.llm.iter().map(|r| (r.role.as_str(), r.model_id.as_str(), r.ledger.requests, r.ledger.completion_tokens)).collect();
        assert_eq!(roles, vec![("editor", "m2", 1, 30), ("gm", "m1", 2, 150)], "役割別 (BTreeMap 順)");
        assert_eq!((snap.total.requests, snap.total.prompt_tokens, snap.total.completion_tokens), (3, 2500, 180), "合計は absorb");
        assert_eq!((snap.image.requests, snap.image.count, snap.image.prompt_tokens, snap.image.completion_tokens), (2, 2, 272, 1056));
        assert!((snap.image.elapsed_sec - 36.8).abs() < 1e-9);

        let text = std::fs::read_to_string(&path).expect("jsonl が書かれる");
        let lines: Vec<serde_json::Value> = text.lines().map(|l| serde_json::from_str(l).expect("1 行 1 JSON")).collect();
        assert_eq!(lines.len(), 5, "1 イベント 1 行");
        assert!(lines.iter().all(|v| v["t_ms"].as_u64().unwrap_or(0) > 1_600_000_000_000), "unix ミリ秒");
        assert_eq!(lines[0]["kind"], "llm");
        assert_eq!(lines[0]["usage"]["completion"], 100);
        assert_eq!(lines[4]["kind"], "image");
        assert_eq!(lines[4]["provider"], "comfy");
        assert!(lines[4]["prompt_tokens"].is_null());
        assert!(text.lines().all(|l| !l.contains("messages") && !l.contains("prompt_text")), "本文は書かない");

        st.reset_session();
        let snap = st.snapshot();
        assert!(snap.llm.is_empty() && snap.total == LlmLedger::default() && snap.image == ImageLedger::default(), "累計だけ消える");
        sink(&UsageEvent::Llm { role: "gm".into(), model_id: "m1".into(), usage: u(10, 1) });
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 6, "jsonl は追記のまま (セッションを跨いで消えない)");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
