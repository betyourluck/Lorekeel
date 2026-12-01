//! 対決 (spec 18 Phase C)。

use super::*;

// =========================================================================
// spec 18 Phase C: 対決 (contest) — 決着まで LLM を介さない交互振り
// =========================================================================

/// 対決テスト用の盤面。player d1+STR5 vs mob d1+腕力3 = 常に player 勝ち (決定論)。
/// on_win が mob HP -1、until = mob HP 0 → 2 ラウンドで決着。
fn contest_yaml() -> &'static str {
    r#"
title: t
start: room
initial_stats: { STR: 5, HP: 10 }
allowed_flags: [battle_open, first_blood]
characters:
  mob:
    name: 石くれ
    stats:
      HP: { initial: 2, min: 0 }
      "腕力": { initial: 3 }
    rolls:
      "体当たり": { stat: "腕力", sides: 1 }
contests:
  brawl:
    description: 石くれとの殴り合い
    opponent: mob
    requires: { kind: flag_is, key: battle_open, value: true }
    player_roll: { stat: STR, sides: 1 }
    opponent_roll: "体当たり"
    on_win:
      flag: first_blood
      narration: 拳が石くれを砕く。
      effects:
        - { op: adjust_stat, entity: mob, key: HP, delta: -1 }
    on_lose:
      effects:
        - { op: adjust_stat, key: HP, delta: -2 }
    until: { kind: stat_at_most, entity: mob, key: HP, value: 0 }
    max_rounds: 10
triggers:
  - id: cheer
    when: { kind: flag_is, key: first_blood, value: true }
    narration: どこかで歓声が上がった。
goal: { kind: flag_is, key: escaped, value: true }
locations:
  room: { description: d, items: {}, exits: [] }
"#
}

/// 【対決の全周: 解禁 gate → 開始 → ラウンド → 決着】attempt_contest は requires で
/// 却下され、解禁後は pending を開き、contest_round が LLM 抜きで帰結を原子適用し、
/// until 成立で閉じる。
#[test]
fn contest_opens_rounds_and_settles_without_llm() {
    let sc = Scenario::from_yaml(contest_yaml()).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    let mut s = sc.initial_state(1);

    // 解禁前は ContestLocked で却下 (delta 全体が無効 = 原子性)。
    let open_op = d(vec![StateOp::AttemptContest { contest: "brawl".into() }]);
    assert!(matches!(adjudicate(&s, &sc, &open_op), Verdict::Reject { .. }));
    // ラウンドを回す対象も無い。
    assert!(matches!(contest_round(&mut s, &sc), Err(ContestError::NoContest)));

    // 解禁 → 開始。apply はダイスを振らない (開くだけ)。
    s.flags.insert("battle_open".into(), true);
    let o = apply(&mut s, &sc, &open_op).unwrap();
    assert!(o.checks.is_empty(), "開始の apply は振らない");
    assert_eq!(s.pending_contest.as_ref().unwrap().contest, "brawl");

    // ラウンド 1: 1d1+5=6 vs 1d1+3=4 → player 勝ち。帰結 (mob HP-1) + トリガー発火。
    let r1 = contest_round(&mut s, &sc).unwrap();
    assert_eq!(r1.outcome, "win");
    assert!(r1.player.success && !r1.opponent.success);
    assert_eq!(r1.narration, "拳が石くれを砕く。");
    assert_eq!(s.entities["mob"]["HP"], 1, "on_win の効果が原子適用される");
    assert!(s.flag("first_blood"));
    assert_eq!(r1.fired.len(), 1, "帰結からトリガーが発火する (歓声)");
    assert!(r1.ended.is_none(), "mob HP 1 なので続く");

    // ラウンド 2: mob HP 0 → until 成立で決着。
    let r2 = contest_round(&mut s, &sc).unwrap();
    let end = r2.ended.expect("決着する");
    assert_eq!((end.rounds, end.wins, end.losses, end.ties), (2, 2, 0, 0));
    assert_eq!(end.reason, "until");
    assert!(s.pending_contest.is_none(), "帳簿は閉じられた");
    // 進行中でなくなったので再度開ける (requires は真のまま)。
    assert!(matches!(adjudicate(&s, &sc, &open_op), Verdict::Accept));
}

/// 【percentile 対抗 + max_rounds 打ち切り + 進行中の再開始却下】degree 順位で勝敗、
/// 同順位は目標値の高い側 (CoC7 準拠)。上限で必ず停止する。
#[test]
fn percentile_contest_compares_degrees_and_max_rounds_backstops() {
    let yaml = r#"
title: t
start: room
initial_stats: { "腕力": 70 }
allowed_flags: []
characters:
  rival:
    name: 好敵手
    stats: { "腕力": { initial: 40 } }
contests:
  arm_wrestle:
    description: 腕相撲
    resolution: percentile
    opponent: rival
    player_roll: { stat: "腕力" }
    opponent_roll: { stat: "腕力" }
    max_rounds: 3
goal: { kind: flag_is, key: escaped, value: true }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    let mut s = sc.initial_state(7);
    apply(&mut s, &sc, &d(vec![StateOp::AttemptContest { contest: "arm_wrestle".into() }]))
        .unwrap();

    // 進行中の再開始は却下 (ContestInProgress)。
    assert!(matches!(
        adjudicate(&s, &sc, &d(vec![StateOp::AttemptContest { contest: "arm_wrestle".into() }])),
        Verdict::Reject { .. }
    ));

    // 3 ラウンド回すと max_rounds で必ず決着。各ラウンドの勝敗は degree 順位 →
    // 同順位なら目標値 (70 > 40 = player) — 返った checks から独立に検証する。
    for i in 0..3 {
        let r = contest_round(&mut s, &sc).unwrap();
        let pr = crate::engine::contest::degree_rank(r.player.degree.as_deref().unwrap());
        let or = crate::engine::contest::degree_rank(r.opponent.degree.as_deref().unwrap());
        let expect = match pr.cmp(&or) {
            std::cmp::Ordering::Greater => "win",
            std::cmp::Ordering::Less => "lose",
            std::cmp::Ordering::Equal => "win", // 目標値 70 > 40 のタイブレーク
        };
        assert_eq!(r.outcome, expect, "round {i}: degree 比較と一致する");
        if i == 2 {
            assert_eq!(r.ended.unwrap().reason, "max_rounds", "上限で必ず停止");
        } else {
            assert!(r.ended.is_none());
        }
    }
    assert!(s.pending_contest.is_none());
}

/// 【validate + 専権】幻の相手・解決不能テンプレート・percentile の stat 欠落は load 時に
/// 弾かれ、contest 帰結フラグは authored 専権 (GM は set_flag できない)。
#[test]
fn contest_validation_and_authored_only_flags() {
    use crate::spine::ScenarioError as E;
    let yaml = r#"
title: t
start: room
initial_stats: { STR: 5 }
allowed_flags: [won]
characters:
  mob:
    name: m
    stats: { "腕力": { initial: 3 } }
contests:
  bad1:
    opponent: ghost
    player_roll: { stat: STR, sides: 6 }
    opponent_roll: { sides: 6 }
  bad2:
    resolution: percentile
    opponent: mob
    player_roll: { sides: 6 }
    opponent_roll: "存在しない技"
  ok:
    opponent: mob
    player_roll: { stat: STR, sides: 6 }
    opponent_roll: { stat: "腕力", sides: 6 }
    on_win: { flag: won }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let errs = sc.validate();
    assert!(errs.iter().any(|e| matches!(e, E::ContestOpponentUnknown { entity, .. } if entity == "ghost")));
    assert!(
        errs.iter().any(|e| matches!(e, E::ContestRollInvalid { detail, .. } if detail.contains("percentile"))),
        "percentile の stat 欠落を弾く: {errs:?}"
    );
    assert!(
        errs.iter().any(|e| matches!(e, E::ContestRollInvalid { detail, .. } if detail.contains("存在しない技"))),
        "解決不能テンプレートを名指しする: {errs:?}"
    );
    assert!(sc.authored_only_flags().contains("won"), "contest 帰結フラグは専権");
}
