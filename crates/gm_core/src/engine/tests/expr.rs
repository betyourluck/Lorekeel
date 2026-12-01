//! 式修正 (spec 19)。

use super::*;

// =========================================================================
// spec 19: 式修正 — 判定の修正値/目標値を stat の式で書く
// =========================================================================

/// 【式修正の評価と「生きた派生値」】additive の修正 = (CON+SIZ)/2 が現在値で評価され、
/// CON が削られると次の判定から補正も落ちる。percentile は式が目標値になる。
#[test]
fn challenge_expr_evaluates_live_values() {
    let yaml = r#"
title: t
start: room
initial_stats: { CON: 13, SIZ: 11, DEX: 35 }
allowed_flags: []
challenges:
  club:
    description: 棍棒で殴る
    expr: "(CON + SIZ) / 2"
    sides: 1
    dc: 1
  dodge:
    resolution: percentile
    description: 回避
    expr: "DEX * 2"
goal: { kind: flag_is, key: never, value: true }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    let mut s = sc.initial_state(1);

    // additive: 修正 = (13+11)/2 = 12。1d1(1)+12 = 13。
    let o = apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(), challenge: "club".into(),
    }])).unwrap();
    assert_eq!(o.checks[0].modifier, 12, "式修正 (CON+SIZ)/2 = 12");
    assert_eq!(o.checks[0].total, 13);

    // percentile: 目標値 = DEX*2 = 70。
    let o2 = apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(), challenge: "dodge".into(),
    }])).unwrap();
    assert_eq!(o2.checks[0].dc, 70, "式が目標値になる");
    assert!(o2.checks[0].degree.is_some());

    // 生きた派生値: CON 13→3 に削ると次の club の修正は (3+11)/2 = 7 へ落ちる。
    s.set_stat(PLAYER, "CON", 3);
    let o3 = apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(), challenge: "club".into(),
    }])).unwrap();
    assert_eq!(o3.checks[0].modifier, 7, "現在値で評価される (手書きシートとの差)");
}

/// 【式修正の閉世界】stat と併記 / 参照 stat 未宣言 / 壊れた式は load 時に名指しされ、
/// contest の RollSpec.expr も同じ検査を通る。
#[test]
fn expr_validation_rejects_broken_and_undeclared() {
    use crate::spine::ScenarioError as E;
    let yaml = r#"
title: t
start: room
initial_stats: { CON: 10 }
allowed_flags: []
characters:
  mob:
    name: m
    stats: { "腕力": { initial: 8 } }
challenges:
  bad_both:
    description: d
    stat: CON
    expr: "CON + 1"
    sides: 6
    dc: 3
  bad_ghost:
    description: d
    expr: "CON + 幻の筋力"
    sides: 6
    dc: 3
  bad_parse:
    description: d
    expr: "(CON +"
    sides: 6
    dc: 3
contests:
  ok_expr:
    opponent: mob
    player_roll: { expr: "CON / 2", sides: 20 }
    opponent_roll: { expr: "腕力 * 2", sides: 20 }
goal: { kind: flag_is, key: never, value: true }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let errs = sc.validate();
    assert!(errs.iter().any(|e| matches!(e, E::ChallengeExprInvalid { challenge, detail }
        if challenge == "bad_both" && detail.contains("同時に書けない"))));
    assert!(errs.iter().any(|e| matches!(e, E::ChallengeExprInvalid { challenge, detail }
        if challenge == "bad_ghost" && detail.contains("幻の筋力"))));
    assert!(errs.iter().any(|e| matches!(e, E::ChallengeExprInvalid { challenge, .. }
        if challenge == "bad_parse")));
    // contest 側の式は健全 (双方とも自分の宣言 stat を参照) — contest 由来のエラーは無い。
    assert!(
        !errs.iter().any(|e| matches!(e, E::ContestRollInvalid { .. })),
        "contest の式修正は通る: {errs:?}"
    );
}
