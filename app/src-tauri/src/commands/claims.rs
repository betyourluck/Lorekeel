//! 即興の設定の台帳 (spec 42 Phase A) — 抽出の client・ターンの表示・jsonl・台帳タブの command。
//!
//! 照合の規則は全部 `harness::claims` の純関数にあり、ここは結線と view DTO への写しだけ。
//! **開発者モードのときだけ抽出する** (機構ごと存在しない opt-in、spec 32 の Jev と同じ)。

use std::path::{Path, PathBuf};

use harness::claims::{ClaimLedger, ClaimVocab, TurnClaims};
use llm_client::LlmClient;
use serde::Serialize;
use tauri::Manager;

use super::files::default_log_dir;
use super::saves::autosave;
use crate::session::{GameSession, SharedSession};
use crate::usage::UsageState;

/// 抽出の client (role = `extract`)。設定は要約の client があればそれ (spec 42 Q1 = 安いモデル)、
/// 無ければ GM と同じ。**ターンごとに作る** — GM の `CacheStat` やコンテキスト使用率に混ぜない
/// (エピローグと同じ理由)。
pub(crate) fn extract_client(app: &tauri::AppHandle, sess: &GameSession) -> Result<LlmClient, String> {
    let config = sess
        .summarizer
        .as_ref()
        .map(|c| c.config().clone())
        .unwrap_or_else(|| sess.client.config().clone());
    LlmClient::new(config)
        .map(|c| c.with_role("extract").with_usage_sink(app.state::<UsageState>().sink()))
        .map_err(|e| format!("抽出の client を作れない: {e}"))
}

/// 台帳の記録先 (`app_data/logs/claims.jsonl` 固定。会話ログの保存先設定に従わない)。
pub(crate) fn claims_log_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    default_log_dir(app).map(|d| d.join("claims.jsonl"))
}

/// 受理ターン 1 回を jsonl へ 1 行追記する。**語りの本文は書かない**。隔離と拒否は抽出器の生の行
/// ごと書く (spec 42「隔離とその出口」の裁定の材料。セーブには入れない)。
pub(crate) fn append_claims_line(
    path: &Path,
    session_id: &str,
    turn: u32,
    model: &str,
    result: &TurnClaims,
) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let t_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let aside = |v: &[harness::claims::Setaside]| {
        v.iter()
            .map(|s| serde_json::json!({ "reason": s.reason, "raw": s.raw }))
            .collect::<Vec<_>>()
    };
    let row = serde_json::json!({
        "t_ms": t_ms,
        "session": session_id,
        "turn": turn,
        "model": model,
        "failed": result.failed,
        "accepted": result.accepted,
        "quarantined": aside(&result.quarantined),
        "rejected": aside(&result.rejected),
        "calling": result.calling.len(),
        "candidates": result.candidates.len(),
        "folded": result.candidates.iter().filter(|c| c.folded).count(),
        "authored": result.authored.len(),
        "alert": result.alert_raised,
    });
    let mut line = serde_json::to_string(&row).map_err(std::io::Error::other)?;
    line.push('\n');
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    f.write_all(line.as_bytes())
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct ValueCountView {
    pub(crate) value: String,
    pub(crate) count: u32,
    pub(crate) first_turn: u32,
    pub(crate) last_turn: u32,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct CallingDriftView {
    pub(crate) speaker: String,
    pub(crate) target: String,
    pub(crate) value: String,
    pub(crate) prior: Vec<ValueCountView>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct ClaimCandidateView {
    pub(crate) subject: String,
    pub(crate) predicate: String,
    pub(crate) qualifier: String,
    pub(crate) prev_value: String,
    pub(crate) prev_turn: u32,
    pub(crate) value: String,
    pub(crate) reappeared: bool,
    /// 印 (包含 / 省略 / 語順)。判定には使わない。
    pub(crate) hint: Option<String>,
    pub(crate) folded: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct AuthoredMismatchView {
    pub(crate) subject: String,
    pub(crate) predicate: String,
    pub(crate) authored_value: String,
    pub(crate) value: String,
    pub(crate) hint: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct ClaimTotalsView {
    pub(crate) valid_rows: u32,
    pub(crate) extracted_turns: u32,
    pub(crate) failed_turns: u32,
    pub(crate) quarantined: u32,
    pub(crate) quarantine_alert_turn: Option<u32>,
}

/// 受理ターン 1 回の台帳の結果 (TurnView.claims)。開発者モードでなければ None。
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct ClaimsTurnView {
    pub(crate) failed: Option<String>,
    pub(crate) accepted: u32,
    pub(crate) quarantined: u32,
    pub(crate) rejected: u32,
    /// このターンで隔離 2 割超に達した。
    pub(crate) alert: bool,
    pub(crate) calling: Vec<CallingDriftView>,
    pub(crate) candidates: Vec<ClaimCandidateView>,
    pub(crate) authored: Vec<AuthoredMismatchView>,
    pub(crate) totals: ClaimTotalsView,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct ClaimRowView {
    pub(crate) id: u32,
    pub(crate) turn: u32,
    pub(crate) subject: String,
    pub(crate) predicate: String,
    pub(crate) qualifier: String,
    pub(crate) value: String,
    pub(crate) change: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct CallingRowView {
    pub(crate) speaker: String,
    pub(crate) target: String,
    pub(crate) values: Vec<ValueCountView>,
}

/// 台帳タブの全量 (有効な行は新しい順)。
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct ClaimsLedgerView {
    pub(crate) totals: ClaimTotalsView,
    pub(crate) calling: Vec<CallingRowView>,
    pub(crate) rows: Vec<ClaimRowView>,
}

fn value_counts(v: &[harness::claims::ValueCount]) -> Vec<ValueCountView> {
    v.iter()
        .map(|c| ValueCountView {
            value: c.value.clone(),
            count: c.count,
            first_turn: c.first_turn,
            last_turn: c.last_turn,
        })
        .collect()
}

fn totals_view(ledger: &ClaimLedger) -> ClaimTotalsView {
    let t = ledger.totals();
    ClaimTotalsView {
        valid_rows: t.valid_rows,
        extracted_turns: t.extracted_turns,
        failed_turns: t.failed_turns,
        quarantined: t.quarantined,
        quarantine_alert_turn: t.quarantine_alert_turn,
    }
}

/// id を人が読む名前へ写す (純関数)。
pub(crate) fn claims_turn_view(v: &ClaimVocab, r: &TurnClaims, ledger: &ClaimLedger) -> ClaimsTurnView {
    ClaimsTurnView {
        failed: r.failed.clone(),
        accepted: r.accepted,
        quarantined: r.quarantined.len() as u32,
        rejected: r.rejected.len() as u32,
        alert: r.alert_raised,
        calling: r
            .calling
            .iter()
            .map(|d| CallingDriftView {
                speaker: v.label(&d.speaker),
                target: v.label(&d.target),
                value: d.value.clone(),
                prior: value_counts(&d.prior),
            })
            .collect(),
        candidates: r
            .candidates
            .iter()
            .map(|c| ClaimCandidateView {
                subject: v.label(&c.subject),
                predicate: c.predicate.clone(),
                qualifier: v.label(&c.qualifier),
                prev_value: c.prev_value.clone(),
                prev_turn: c.prev_turn,
                value: c.value.clone(),
                reappeared: c.reappeared,
                hint: c.hint.map(|h| h.label().to_string()),
                folded: c.folded,
            })
            .collect(),
        authored: r
            .authored
            .iter()
            .map(|a| AuthoredMismatchView {
                subject: v.label(&a.subject),
                predicate: a.predicate.clone(),
                authored_value: a.authored_value.clone(),
                value: a.value.clone(),
                hint: a.hint.map(|h| h.label().to_string()),
            })
            .collect(),
        totals: totals_view(ledger),
    }
}

pub(crate) fn claims_ledger_view(v: &ClaimVocab, ledger: &ClaimLedger) -> ClaimsLedgerView {
    let mut rows: Vec<ClaimRowView> = ledger
        .valid_rows()
        .into_iter()
        .map(|r| ClaimRowView {
            id: r.id,
            turn: r.turn,
            subject: v.label(&r.subject),
            predicate: r.predicate.clone(),
            qualifier: if r.qualifier.is_empty() { String::new() } else { v.label(&r.qualifier) },
            value: r.value.clone(),
            change: r.change,
        })
        .collect();
    rows.reverse();
    ClaimsLedgerView {
        totals: totals_view(ledger),
        calling: ledger
            .calling_table()
            .iter()
            .map(|c| CallingRowView {
                speaker: v.label(&c.speaker),
                target: v.label(&c.target),
                values: value_counts(&c.values),
            })
            .collect(),
        rows,
    }
}

/// 受理ターンの抽出結果を台帳に入れ、jsonl に書き、表示を返す。抽出は呼び出し側が Jev と並行に
/// 済ませておく (spec 42 Q8)。
pub(crate) fn record_claims(
    app: &tauri::AppHandle,
    sess: &mut GameSession,
    vocab: &ClaimVocab,
    model: &str,
    extracted: Result<Vec<serde_json::Value>, String>,
) -> ClaimsTurnView {
    let turn = sess.state.turn;
    let authored = harness::claims::authored_values(&sess.state);
    let result = sess.claims.record_turn(turn, extracted, vocab, &authored);
    if let Some(e) = &result.failed {
        eprintln!("[claims] 抽出に失敗 (ターンは続行・未抽出に数える): {e}");
    }
    if let Some(path) = claims_log_path(app) {
        if let Err(e) = append_claims_line(&path, &sess.session_id, turn, model, &result) {
            eprintln!("[claims] jsonl の追記に失敗: {e}");
        }
    }
    claims_turn_view(vocab, &result, &sess.claims)
}

/// 台帳タブの全量。
#[tauri::command]
pub(crate) async fn claims_view(session: tauri::State<'_, SharedSession>) -> Result<ClaimsLedgerView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let vocab = ClaimVocab::from_scenario(&sess.scenario, &sess.state);
    Ok(claims_ledger_view(&vocab, &sess.claims))
}

/// 台帳の行を取り下げる (墓標を追記・物理削除はしない)。成功後は即時 autosave。
#[tauri::command]
pub(crate) async fn claims_retract(
    app: tauri::AppHandle,
    id: u32,
    session: tauri::State<'_, SharedSession>,
) -> Result<ClaimsLedgerView, String> {
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが開始されていません")?;
    let turn = sess.state.turn;
    sess.claims.retract(id, turn).map_err(|e| e.to_string())?;
    autosave(&app, sess);
    let vocab = ClaimVocab::from_scenario(&sess.scenario, &sess.state);
    Ok(claims_ledger_view(&vocab, &sess.claims))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    fn vocab() -> ClaimVocab {
        ClaimVocab {
            characters: BTreeMap::from([("marta".to_string(), "マルタ".to_string())]),
            player_name: "アラン".into(),
            attr_keys: BTreeSet::new(),
            ..Default::default()
        }
    }

    fn calling(value: &str) -> serde_json::Value {
        serde_json::json!({"subject": "marta", "subject_kind": "person", "predicate": "呼び方",
                           "qualifier": "player", "value": value})
    }

    /// 表示は id でなく名前で出す (話し手・相手)。件数は「緑を単独で出さない」ために必ず載る。
    #[test]
    fn turn_view_shows_names_and_totals() {
        let v = vocab();
        let mut l = ClaimLedger::default();
        l.record_turn(5, Ok(vec![calling("アランさん")]), &v, &BTreeMap::new());
        let r = l.record_turn(24, Ok(vec![calling("アラン"), serde_json::json!({"subject": "marta",
            "predicate": "口癖", "value": "でしょ"})]), &v, &BTreeMap::new());
        let view = claims_turn_view(&v, &r, &l);
        assert_eq!(view.calling.len(), 1);
        assert_eq!((view.calling[0].speaker.as_str(), view.calling[0].target.as_str()), ("マルタ", "アラン"));
        assert_eq!(view.calling[0].prior[0].value, "アランさん");
        assert_eq!(view.quarantined, 1);
        assert_eq!(view.totals.extracted_turns, 2);
        assert_eq!(view.totals.valid_rows, 2);

        let ledger = claims_ledger_view(&v, &l);
        assert_eq!(ledger.rows[0].turn, 24, "新しい順");
        assert_eq!(ledger.calling[0].values.len(), 2);
    }

    /// jsonl は 1 ターン 1 行で、隔離の生の行を持ち、語りの本文を持たない。
    #[test]
    fn claims_jsonl_appends_one_line_with_quarantine_rows() {
        let v = vocab();
        let mut l = ClaimLedger::default();
        let r = l.record_turn(3, Ok(vec![serde_json::json!({"subject": "marta", "predicate": "口癖",
            "value": "でしょ"})]), &v, &BTreeMap::new());
        let dir = crate::test_support::unique_temp_dir("claims");
        let path = dir.join("logs").join("claims.jsonl");
        append_claims_line(&path, "1700000000001", 3, "gemini-3.8-flash", &r).expect("書ける");
        append_claims_line(&path, "1700000000001", 4, "gemini-3.8-flash", &TurnClaims::default()).expect("書ける");
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        let row: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(row["session"], "1700000000001");
        assert_eq!(row["turn"], 3);
        assert_eq!(row["quarantined"][0]["reason"], "predicate_out_of_vocab");
        assert_eq!(row["quarantined"][0]["raw"]["value"], "でしょ");
        assert!(row.get("narration").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
