//! spec 35 Phase E の計器 — `play --observe <path.jsonl>`。
//!
//! 台本プレイの 1 ターンごとに、GM の提案がどの形で返ったか (段の配列 / 文字列 / 壊れた出力)・
//! 何で却下されたか・受理された語りの段の内訳を jsonl に 1 行書く。
//!
//! **本番のループは変えない**: `LlmClient` を [`Recorder`] で包んで `run_turn` に渡すだけ
//! (`DeltaProposer` の依存性逆転)。語りの形 (`Narration::Segments` / `Raw`) は話者の解決の後には
//! 残らない (セーブにも `TurnOutcome` にも無い) ので、提案を受け取った瞬間に記録するしかない。
//!
//! 出力は測定用で、本文は「」/ `“”` を含む地の文の段だけを載せる (③の手作業分類の素材)。
//! app のログ (本文を書かない規則) とは別物。

use std::sync::{LazyLock, Mutex};

use gm_core::{RejectReason, Speaker};
use harness::{DeltaProposer, HarnessError, RetryCause, TurnOutcome};
use llm_client::ChatMessage;
use serde::Serialize;

/// 提案 1 回の形。
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "form", rename_all = "snake_case")]
pub(crate) enum Proposal {
    /// 段の配列 (単一オブジェクトの救済もここ)。`speakers` は話者の欄の生の文字列 (地の文は数えない)。
    /// `ops` は提案した op の種類 (`move` / `set_flag` …、書かれた順)。却下の後の再提出で何が消えたかを見る。
    /// `leaks` は⑦ GM 向けの書式で書かれた地の文の行 ([`is_format_leak`])。**話者の解決の前**に拾う —
    /// 解決は id の引ける漏れを台詞の段に戻す (spec 35 `gm_format_rescue`) ので、受理後の段からは数えられない。
    Segments {
        count: usize,
        speakers: Vec<String>,
        ops: Vec<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        leaks: Vec<String>,
    },
    /// 文字列で返った (gm_core の救済で段に分けられる)。`leaks` は上と同じ。
    Raw {
        chars: usize,
        ops: Vec<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        leaks: Vec<String>,
    },
    /// 構造化出力が壊れて読めなかった (`LlmError::Parse`)。
    Malformed,
    /// それ以外の提案者の失敗 (接続など)。
    Error { detail: String },
}

impl Proposal {
    fn of(r: &Result<gm_core::StateDelta, HarnessError>) -> Self {
        match r {
            Ok(d) => match &d.narration {
                gm_core::Narration::Segments(segs) => Proposal::Segments {
                    count: segs.len(),
                    speakers: segs.iter().filter_map(|s| s.speaker.clone()).collect(),
                    ops: op_names(&d.ops),
                    leaks: segs
                        .iter()
                        .filter(|s| s.speaker.as_deref().map_or(true, |l| l.trim().is_empty()))
                        .flat_map(|s| leak_lines(&s.text))
                        .collect(),
                },
                gm_core::Narration::Raw(text) => Proposal::Raw {
                    chars: text.chars().count(),
                    ops: op_names(&d.ops),
                    leaks: leak_lines(text),
                },
            },
            Err(HarnessError::Proposer(llm_client::LlmError::Parse { .. })) => Proposal::Malformed,
            Err(e) => Proposal::Error { detail: e.to_string() },
        }
    }
}

/// 地の文の中の⑦の行 (前後の空白を落とす)。
fn leak_lines(text: &str) -> Vec<String> {
    text.lines().filter(|l| is_format_leak(l)).map(|l| l.trim().to_string()).collect()
}

/// op の種類の名前 (serde のタグ `op` の値)。
fn op_names(ops: &[gm_core::StateOp]) -> Vec<String> {
    ops.iter()
        .filter_map(|op| serde_json::to_value(op).ok()?.get("op")?.as_str().map(str::to_string))
        .collect()
}

/// ⑦ GM 向けの書式の漏れ: 地の文の 1 行が `名前 (id):「…」` (直前の語りの還流 = `plain_for_gm` の台詞の形) で
/// 始まっているか。E-1 2 周目で GM がこの形をそのまま地の文の段に書いた (画面に id が出て、声も付かない)。
/// 括弧とコロンは全角も受ける (書き写すときに全角へ崩れうるため)。表示用の `名前「…」` は③の側で数える。
pub(crate) fn is_format_leak(line: &str) -> bool {
    static LEAK: LazyLock<regex::Regex> = LazyLock::new(|| {
        // 名前 (空でない・括弧を含まない) + 任意の空白 + 括弧に入った空白の無い id + コロン + 「
        regex::Regex::new(r"^\s*\S[^()（）]*?\s?[(（][^\s()（）]+[)）]\s?[:：]\s?「").expect("固定の正規表現")
    });
    LEAK.is_match(line)
}

/// 提案者を包み、提案の形を記録する。`enabled` が偽なら何も記録しない (= `--observe` 無しの経路)。
pub(crate) struct Recorder<'a, P> {
    inner: &'a P,
    log: Option<Mutex<Vec<Proposal>>>,
}

impl<'a, P> Recorder<'a, P> {
    pub(crate) fn new(inner: &'a P, enabled: bool) -> Self {
        Self { inner, log: enabled.then(|| Mutex::new(Vec::new())) }
    }

    pub(crate) fn into_proposals(self) -> Vec<Proposal> {
        self.log.map(|m| m.into_inner().unwrap_or_default()).unwrap_or_default()
    }
}

impl<P: DeltaProposer> DeltaProposer for Recorder<'_, P> {
    async fn propose(&self, messages: &[ChatMessage]) -> Result<gm_core::StateDelta, HarnessError> {
        let r = self.inner.propose(messages).await;
        if let Some(log) = &self.log {
            if let Ok(mut g) = log.lock() {
                g.push(Proposal::of(&r));
            }
        }
        r
    }

    /// 包んだ提案者の方針をそのまま伝える (伝えないと計測のときだけ strict になる)。
    fn speaker_policy(&self) -> gm_core::SpeakerPolicy {
        self.inner.speaker_policy()
    }
}

/// やり直し 1 回の原因 (`RetryCause` の jsonl 形)。
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum RetryRecord {
    Rejected { reasons: Vec<RejectReason> },
    Malformed { detail: String },
}

/// 受理された語りの段の内訳。
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub(crate) struct SegCounts {
    /// 地の文。
    pub narr: usize,
    /// 登場人物か主人公の台詞。
    pub dlg: usize,
    /// 名もない人物の台詞。
    pub extra: usize,
}

/// jsonl の 1 行 (1 ターン)。
#[derive(Debug, Clone, Serialize)]
pub(crate) struct TurnRecord {
    pub model: String,
    pub package: String,
    /// 台本の何行目の行動か (1 始まり、空行は数えない)。
    pub index: usize,
    /// ターン後の `GameState.turn` (却下・失敗なら変わらない)。
    pub turn: u32,
    /// 台本の行頭の `[P1]` のような印。誘いの行動を自然な行動と分けて集計するため。
    pub tag: Option<String>,
    pub accepted: bool,
    pub attempts: u32,
    pub proposals: Vec<Proposal>,
    pub retries: Vec<RetryRecord>,
    /// 試行上限で失敗したときの最後の却下理由。
    pub last_reasons: Vec<RejectReason>,
    /// 提案者の失敗でターンが落ちたときの理由。
    pub error: Option<String>,
    pub segs: SegCounts,
    /// 「」/『』/`“”` を含む地の文の段の本文。
    pub quote_lines: Vec<String>,
    /// ⑦ GM 向けの書式 `名前 (id):「…」` で書かれた地の文の行 ([`is_format_leak`])。受理された提案
    /// (最後の提案) の、話者の解決の**前**の行 — id の引ける漏れは受理後には台詞の段に戻っている。
    pub format_leaks: Vec<String>,
    /// 話者の方針が lenient のとき、引けない話者名で地の文へ降ろした段の理由 (strict なら空)。
    pub demoted: Vec<RejectReason>,
    pub moved: bool,
    pub requests: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
}

/// ターンの外から渡す値 (モデル名・台本の位置・移動・usage の差分)。
pub(crate) struct TurnMeta<'a> {
    pub model: &'a str,
    pub package: &'a str,
    pub index: usize,
    pub tag: Option<String>,
    pub turn: u32,
    pub moved: bool,
    pub usage: (u64, u64, u64),
}

/// 1 ターンの記録を組む (純関数)。
pub(crate) fn turn_record(
    meta: TurnMeta<'_>,
    outcome: &Result<TurnOutcome, HarnessError>,
    proposals: Vec<Proposal>,
) -> TurnRecord {
    let mut r = TurnRecord {
        model: meta.model.to_string(),
        package: meta.package.to_string(),
        index: meta.index,
        turn: meta.turn,
        tag: meta.tag,
        accepted: false,
        attempts: 0,
        proposals,
        retries: Vec::new(),
        last_reasons: Vec::new(),
        error: None,
        segs: SegCounts::default(),
        quote_lines: Vec::new(),
        format_leaks: Vec::new(),
        demoted: Vec::new(),
        moved: meta.moved,
        requests: meta.usage.0,
        prompt_tokens: meta.usage.1,
        completion_tokens: meta.usage.2,
    };
    match outcome {
        Ok(TurnOutcome::Accepted { segments, attempts, retries, demoted, .. }) => {
            r.accepted = true;
            r.attempts = *attempts;
            r.demoted = demoted.clone();
            r.format_leaks = match r.proposals.last() {
                Some(Proposal::Segments { leaks, .. } | Proposal::Raw { leaks, .. }) => leaks.clone(),
                _ => Vec::new(),
            };
            r.retries = retries
                .iter()
                .map(|c| match c {
                    RetryCause::Rejected(reasons) => RetryRecord::Rejected { reasons: reasons.clone() },
                    RetryCause::Malformed { detail } => {
                        RetryRecord::Malformed { detail: detail.chars().take(300).collect() }
                    }
                })
                .collect();
            for seg in segments {
                match &seg.speaker {
                    None => {
                        r.segs.narr += 1;
                        if seg.text.contains(['「', '『', '“']) {
                            r.quote_lines.push(seg.text.clone());
                        }
                    }
                    Some(Speaker::Entity(_)) => r.segs.dlg += 1,
                    Some(Speaker::Extra(_)) => r.segs.extra += 1,
                }
            }
        }
        Ok(TurnOutcome::Rejected { last_reasons, attempts }) => {
            r.attempts = *attempts;
            r.last_reasons = last_reasons.clone();
        }
        Err(e) => r.error = Some(e.to_string()),
    }
    r
}

/// 台本の行頭の `[TAG]` を取り出す。TAG は ASCII の英数字・`_`・`-` で 1〜16 字。
/// 印の後に行動が無ければ印として扱わない (行をそのまま行動にする)。
pub(crate) fn split_tag(line: &str) -> (Option<String>, &str) {
    let Some(body) = line.strip_prefix('[') else { return (None, line) };
    let Some(end) = body.find(']') else { return (None, line) };
    let tag = &body[..end];
    let rest = body[end + 1..].trim_start();
    let ok = (1..=16).contains(&tag.len())
        && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if !ok || rest.is_empty() {
        return (None, line);
    }
    (Some(tag.to_string()), rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gm_core::{Lang, Scenario, Segment, StateDelta, StateOp};
    use std::collections::VecDeque;

    /// 台本どおりに結果を返す fake 提案者。
    struct Fake(Mutex<VecDeque<Result<StateDelta, HarnessError>>>);
    impl DeltaProposer for Fake {
        async fn propose(&self, _m: &[ChatMessage]) -> Result<StateDelta, HarnessError> {
            self.0
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Err(HarnessError::NoProposal("台本が尽きた".into())))
        }
    }

    fn spoken(lines: &[(&str, &str)]) -> StateDelta {
        let segs = lines
            .iter()
            .map(|(sp, t)| Segment { speaker: (!sp.is_empty()).then(|| sp.to_string()), text: t.to_string() })
            .collect::<Vec<_>>();
        StateDelta::new(segs, vec![])
    }

    fn parse_error() -> HarnessError {
        HarnessError::Proposer(llm_client::LlmError::Parse {
            raw: "壊れた出力".into(),
            source: serde_json::from_str::<StateDelta>("not json").unwrap_err(),
        })
    }

    /// 【①の素】提案の形を 1 回ごとに記録する — 段の配列・文字列・壊れた出力・接続の失敗を区別し、
    /// 話者の欄は生の文字列で残す (誤った却下の仕分けに使う)。`--observe` 無しなら何も記録しない。
    #[tokio::test]
    async fn recorder_records_the_form_of_each_proposal() {
        let mut with_ops = spoken(&[("", "教室。"), ("あかり", "やあ")]);
        with_ops.ops = vec![
            StateOp::Move { to: "cafe".into() },
            StateOp::SetFlag { key: "met".into(), value: true },
        ];
        let fake = Fake(Mutex::new(VecDeque::from(vec![
            Ok(with_ops),
            Ok(StateDelta::new("凛花「遅い」", vec![StateOp::AddItem { item: "鍵".into() }])),
            Err(parse_error()),
            Err(HarnessError::NoProposal("切れた".into())),
        ])));
        let rec = Recorder::new(&fake, true);
        for _ in 0..4 {
            let _ = rec.propose(&[]).await;
        }
        assert_eq!(
            rec.into_proposals(),
            vec![
                Proposal::Segments {
                    count: 2,
                    speakers: vec!["あかり".into()],
                    ops: vec!["move".into(), "set_flag".into()],
                    leaks: vec![],
                },
                Proposal::Raw { chars: 6, ops: vec!["add_item".into()], leaks: vec![] },
                Proposal::Malformed,
                Proposal::Error { detail: "提案が得られない: 切れた".into() },
            ]
        );

        let fake = Fake(Mutex::new(VecDeque::from(vec![Ok(spoken(&[("", "x")]))])));
        let rec = Recorder::new(&fake, false);
        assert!(rec.propose(&[]).await.is_ok(), "包んでも結果はそのまま返る");
        assert!(rec.into_proposals().is_empty(), "無効なら記録しない");
    }

    fn scenario() -> Scenario {
        Scenario::from_yaml(
            r#"
title: t
start: cafe
goal: { kind: always }
characters:
  rinka: { name: 凛花 }
  alice: { name: アリス }
locations:
  cafe: { description: 喫茶店, present: [rinka], exits: [] }
"#,
        )
        .unwrap()
    }

    /// 【②③④の素】run_turn を本物のまま通し、却下の理由・段の内訳・「」を含む地の文を 1 行にまとめる。
    /// 1 回目は不在のアリスの台詞で却下、2 回目は地の文 (店名の「」)・台詞・名もない人物で受理。
    #[tokio::test]
    async fn turn_record_carries_retries_segments_and_quote_lines() {
        let sc = scenario();
        let mut s = sc.initial_state(1);
        let fake = Fake(Mutex::new(VecDeque::from(vec![
            Ok(spoken(&[("alice", "やあ")])),
            Ok(spoken(&[
                ("", "喫茶「夕凪」の看板が鳴る。"),
                ("rinka", "遅いわね"),
                ("店員", "いらっしゃい"),
                ("", "奥から声がした。\n山崎凛花 (rinka):「お待たせ」"),
            ])),
        ])));
        let rec = Recorder::new(&fake, true);
        let outcome =
            harness::run_turn(&rec, &mut s, &sc, "入る", 3, Lang::Ja, &[], &[], &[], &[], &[], &[], &[]).await;
        let meta = TurnMeta {
            model: "m",
            package: "p",
            index: 1,
            tag: Some("P1".into()),
            turn: s.turn,
            moved: false,
            usage: (2, 100, 10),
        };
        let r = turn_record(meta, &outcome, rec.into_proposals());
        assert!(r.accepted);
        assert_eq!(r.attempts, 2);
        assert_eq!(r.proposals.len(), 2);
        // 漏れの行は解決で rinka の台詞の段に戻る (spec 35 gm_format_rescue) = 台詞 2・地の文 2。
        assert_eq!(r.segs, SegCounts { narr: 2, dlg: 2, extra: 1 });
        assert_eq!(r.quote_lines, vec!["喫茶「夕凪」の看板が鳴る。".to_string()], "「」を含む地の文の段");
        assert_eq!(
            r.format_leaks,
            vec!["山崎凛花 (rinka):「お待たせ」".to_string()],
            "⑦ は受理された提案の地の文から、解決の前に行単位で拾う (店名の「」は拾わない)"
        );
        assert!(r.demoted.is_empty(), "strict の提案者は降ろさない");
        let RetryRecord::Rejected { reasons } = &r.retries[0] else { panic!("却下のはず: {:?}", r.retries) };
        assert!(matches!(reasons[0], RejectReason::SpeakerNotPresent { .. }), "{reasons:?}");
        assert_eq!((r.requests, r.prompt_tokens, r.completion_tokens), (2, 100, 10));

        let line = serde_json::to_string(&r).unwrap();
        assert!(!line.contains('\n'), "jsonl は 1 行");
        let v: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["retries"][0]["kind"], "rejected");
        assert_eq!(v["retries"][0]["reasons"][0]["code"], "speaker_not_present");
        assert_eq!(v["proposals"][0]["form"], "segments");
        assert_eq!(v["tag"], "P1");
        assert_eq!(v["format_leaks"][0], "山崎凛花 (rinka):「お待たせ」");
    }

    /// 【spec 35 の逃げ道の計測】Recorder は包んだ提案者の話者の方針をそのまま伝える (伝えないと
    /// 計測のときだけ strict になり、lenient のモデルを測れない)。lenient で地の文へ降ろした段の理由は
    /// `demoted` に、救済した書式漏れは提案の `leaks` と `format_leaks` に残る。
    #[tokio::test]
    async fn recorder_passes_the_speaker_policy_through_and_records_demotions() {
        struct LenientFake(Fake);
        impl DeltaProposer for LenientFake {
            async fn propose(&self, m: &[ChatMessage]) -> Result<StateDelta, HarnessError> {
                self.0.propose(m).await
            }
            fn speaker_policy(&self) -> gm_core::SpeakerPolicy {
                gm_core::SpeakerPolicy::Lenient
            }
        }
        let sc = scenario();
        let mut s = sc.initial_state(1);
        let fake = LenientFake(Fake(Mutex::new(VecDeque::from(vec![Ok(spoken(&[
            ("凛花さん", "待って"),
            ("", "凛花 (rinka):「遅いわね」"),
        ]))]))));
        let rec = Recorder::new(&fake, true);
        assert_eq!(rec.speaker_policy(), gm_core::SpeakerPolicy::Lenient);
        let outcome =
            harness::run_turn(&rec, &mut s, &sc, "入る", 3, Lang::Ja, &[], &[], &[], &[], &[], &[], &[]).await;
        let meta = TurnMeta { model: "m", package: "p", index: 1, tag: None, turn: s.turn, moved: false, usage: (1, 0, 0) };
        let r = turn_record(meta, &outcome, rec.into_proposals());
        assert!(r.accepted && r.attempts == 1, "{r:?}");
        assert!(matches!(&r.demoted[..], [RejectReason::UnknownSpeaker { label, .. }] if label == "凛花さん"), "{:?}", r.demoted);
        assert_eq!(r.segs, SegCounts { narr: 1, dlg: 1, extra: 0 }, "降ろした段は地の文・漏れは台詞");
        assert_eq!(r.format_leaks, vec!["凛花 (rinka):「遅いわね」".to_string()]);
        let v: serde_json::Value = serde_json::to_value(&r).unwrap();
        assert_eq!(v["demoted"][0]["code"], "unknown_speaker");
        assert_eq!(v["proposals"][0]["leaks"][0], "凛花 (rinka):「遅いわね」");
    }

    /// 【⑦】GM 向けの書式 `名前 (id):「…」` だけを漏れとして拾う。店名の「」・表示用の `名前「…」`
    /// (③の側)・括弧の後にコロンの無い地の文は拾わない。全角の括弧とコロンは受ける。
    #[test]
    fn format_leak_detects_only_the_gm_facing_dialogue_form() {
        for leak in [
            "山崎源蔵 (genzo):「いらっしゃい」",
            "岬あかり(akari):「やあ」",
            "源蔵 （genzo）：「よう」",
            "  店員 (clerk):「毎度」",
        ] {
            assert!(is_format_leak(leak), "漏れとして拾うべき: {leak}");
        }
        for not_leak in [
            "喫茶「夕凪」の看板が鳴る。",
            "岬あかり「やあ」",
            "彼は (小声で) 言った「待って」",
            "メモ (2):",
            "(genzo):「名前の無い行」",
            "源蔵 (gen zo):「空白入りは id ではない」",
            "",
        ] {
            assert!(!is_format_leak(not_leak), "漏れではない: {not_leak}");
        }
    }

    /// 【台本の印】行頭の `[P1]` だけを印として取り、行動からは外す。印の形でないものは行動のまま。
    #[test]
    fn split_tag_takes_only_a_bracketed_ascii_prefix() {
        assert_eq!(split_tag("[P1] 源蔵さんはどう思う？"), (Some("P1".into()), "源蔵さんはどう思う？"));
        assert_eq!(split_tag("[probe-2]入る"), (Some("probe-2".into()), "入る"));
        assert_eq!(split_tag("源蔵さんはどう思う？"), (None, "源蔵さんはどう思う？"));
        assert_eq!(split_tag("[気持ち] 黙る"), (None, "[気持ち] 黙る"), "ASCII でない印は印ではない");
        assert_eq!(split_tag("[P1]"), (None, "[P1]"), "行動が無ければ印として扱わない");
        assert_eq!(split_tag("[P1 入る"), (None, "[P1 入る"));
    }
}
