//! authored な参照の lint (場所・challenge / contest・移動先)。

use super::*;

/// 【spec 21 同梱 lint: 幻の場所を指す location_is】`at` が宣言されていない場所だと
/// その Gate は永久に false — challenge の requires なら一度も選べず、出口なら通れない。
/// エラーも警告も出ないので作者は気づけなかった (実例: LLM 生成の `at: inventory`)。
/// 入れ子 (all/any) の葉まで舐め、宣言済みの場所には出ない (偽陽性なし)。
#[test]
fn lints_location_is_pointing_at_unknown_location() {
    let yaml = r#"
title: t
start: room
allowed_flags: [a]
challenges:
  equip:
    resolution: none
    requires:
      kind: all
      of:
        - { kind: location_is, at: inventory }
        - { kind: location_is, at: room }
    on_success: { flag: a }
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "lint は load を拒否しない: {:?}", sc.validate());
    let lints = sc.lints();
    let hits: Vec<_> = lints
        .iter()
        .filter_map(|l| match l {
            crate::ScenarioError::UnknownLocationInGate { origin, at } => Some((origin, at)),
            _ => None,
        })
        .collect();
    assert_eq!(hits.len(), 1, "幻の場所だけを名指しする (room は出ない): {lints:?}");
    assert_eq!(hits[0].1, "inventory");
    assert!(hits[0].0.contains("equip"), "どこの Gate かを名指しする: {:?}", hits[0].0);
}

/// 【lint: authored effects の死んだ参照】トリガー効果は検証を通らない (信頼済で apply_ops
/// 直行) ので、`attempt_challenge` の id を typo すると**エラーも警告もなく判定が起きない** —
/// トリガー自身は発火して narration だけ出るため、作者には「たまに判定が出ない」としか見えない。
/// 未知フィールド lint の射程外でもある (キーも値も文字列として正しく、参照先が無いだけ)。
///
/// `attempt_contest` 版は実害が重い: id 未検証のまま pending_contest に入るので、幻の対決が
/// 居座って以後の対決が全部 `ContestInProgress` で却下される。どちらも **lint** (load 拒否に
/// すると、この typo を含む配布済み content が受領側で開けなくなる = 沈黙より悪い)。
#[test]
fn lints_dangling_challenge_and_contest_refs_in_authored_effects() {
    let yaml = r#"
title: t
start: room
allowed_flags: [踏んだ, 回避]
challenges:
  trap_dodge:
    sides: 20
    dc: 10
    on_success: { flag: 回避 }
triggers:
  - id: trap
    when: { kind: flag_is, key: 踏んだ, value: true }
    effects:
      - op: attempt_challenge
        entity: player
        challenge: trap_dodgeX
      - op: attempt_contest
        contest: brawlX
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "lint は load を拒否しない: {:?}", sc.validate());
    let lints = sc.lints();
    assert!(
        lints.iter().any(|l| matches!(l,
            crate::ScenarioError::UnknownChallengeInEffects { origin, challenge }
                if challenge == "trap_dodgeX" && origin.contains("trap"))),
        "幻 challenge を出所つきで名指しする: {lints:?}"
    );
    assert!(
        lints.iter().any(|l| matches!(l,
            crate::ScenarioError::UnknownContestInEffects { contest, .. }
                if contest == "brawlX")),
        "幻 contest も名指しする: {lints:?}"
    );
    assert_eq!(lints.len(), 2, "既知 id (trap_dodge) には出ない = 偽陽性なし: {lints:?}");
}

/// 【lint: authored effects の死んだ行き先】トリガー効果の `move` は**出口も gate も見ない** —
/// 落とし穴・転移・場面転換を出口を偽装せずに書けるのが authored 専権の価値だが、その裏返しで
/// 行き先を typo すると主人公は**宣言されていない場所に立つ**。出口も説明文も無く、エラーも
/// 警告も出ないので作者は気づけない (challenge/contest の死んだ参照と同じ一族・同じ機序で
/// 未知フィールド lint の射程外)。**lint** — 壊れた盤面でもプレイは続くので load は拒否しない。
///
/// LLM の `move` はこの穴を持たない (`adjudicate` が `NoExit` で却下する) ため、対象は
/// 検証を通らない authored effects だけでよい。
#[test]
fn lints_dangling_move_destination_in_authored_effects() {
    let yaml = r#"
title: t
start: cell
allowed_flags: [引いた, 落ちた]
challenges:
  jump:
    sides: 20
    dc: 10
    on_success: { flag: 落ちた, effects: [{ op: move, to: corridorX }] }
triggers:
  - id: trapdoor
    when: { kind: flag_is, key: 引いた, value: true }
    effects:
      - { op: move, to: pitX }
      - { op: move, to: pit }
locations:
  cell: { description: d, items: {}, exits: [] }
  pit: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "lint は load を拒否しない: {:?}", sc.validate());
    let lints = sc.lints();
    assert!(
        lints.iter().any(|l| matches!(l,
            crate::ScenarioError::UnknownLocationInEffects { origin, to }
                if to == "pitX" && origin.contains("trapdoor"))),
        "トリガー効果の幻の行き先を出所つきで名指しする: {lints:?}"
    );
    assert!(
        lints.iter().any(|l| matches!(l,
            crate::ScenarioError::UnknownLocationInEffects { origin, to }
                if to == "corridorX" && origin.contains("jump"))),
        "challenge の帰結効果でも同じく名指しする: {lints:?}"
    );
    assert_eq!(lints.len(), 2, "宣言済みの pit には出ない = 偽陽性なし: {lints:?}");
}
