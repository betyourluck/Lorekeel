//! 能力 (skills) と文字列 attributes。

use super::*;

// -------------------------------------------------------------------------
// 閉世界 capability PoC: 能力は宣言された閉じた集合。開花は authored トリガーのみ。
// = メアリー・スー (その場で能力開花) の構造遮断。未宣言の力は存在しない。
// -------------------------------------------------------------------------

/// 【宣言】スキルはシナリオ宣言から読まれる (player=initial_skills, NPC=CharacterDef.skills)。
#[test]
fn skills_load_from_declaration() {
    let sc = awakening();
    let s = sc.initial_state(7);
    assert!(s.has_skill(PLAYER, "剣術"), "player の宣言済みスキル");
    assert!(s.has_skill("alice", "癒し"), "NPC の宣言済みスキル");
    assert!(!s.has_skill(PLAYER, "予知"), "未宣言/未開花の能力は存在しない");
}

/// 【能力 gate】予知を持たないうちは、予知 gate の扉を越えられない。
#[test]
fn has_skill_gate_blocks_without_skill() {
    let sc = awakening();
    let s = sc.initial_state(7);
    let v = adjudicate(&s, &sc, &d(vec![StateOp::Move { to: "beyond".into() }]));
    assert!(!v.is_accept(), "予知が無ければ beyond へ出られない");
}

/// 【メアリー・スー遮断】LLM が grant_skill で能力をその場で生やそうとしても却下される。
#[test]
fn llm_proposed_grant_skill_is_rejected() {
    let sc = awakening();
    let mut s = sc.initial_state(7);
    let delta = d(vec![StateOp::GrantSkill { entity: PLAYER.into(), skill: "予知".into() }]);
    match adjudicate(&s, &sc, &delta) {
        Verdict::Reject { reasons } => assert!(reasons.iter().any(|r| matches!(
            r,
            RejectReason::SkillGrantNotAllowed { skill, .. } if skill == "予知"
        ))),
        Verdict::Accept => panic!("LLM の能力開花を受理してはならない (メアリー・スー)"),
    }
    // apply も却下し、state は無傷 (予知は生えない)。
    assert!(apply(&mut s, &sc, &delta).is_err());
    assert!(!s.has_skill(PLAYER, "予知"));
    assert_eq!(s.turn, 0);
}

/// 【正規の開花】儀式 (フラグ) → トリガー grant_skill が予知を開花 → 予知 gate を越えて goal。
/// 開花は authored トリガーの専権であり、その後の能力 gate が正しく通る (双対の正面)。
#[test]
fn trigger_awakens_skill_then_gate_passes() {
    let sc = awakening();
    let mut s = sc.initial_state(7);
    assert!(!is_goal(&s, &sc));

    // 儀式を行う → トリガー awaken_foresight が発火し予知を開花。
    let out = apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "awakening_rite".into(), value: true }]))
        .expect("儀式は行える");
    assert!(out.fired.iter().any(|f| f.id == "awaken_foresight"), "トリガーが開花を起こす");
    assert!(s.has_skill(PLAYER, "予知"), "authored トリガーは能力を付与できる");

    // 今度は予知 gate の扉を越えられる。
    apply(&mut s, &sc, &d(vec![StateOp::Move { to: "beyond".into() }]))
        .expect("予知を得たので beyond へ出られる");
    assert!(is_goal(&s, &sc), "goal (beyond) 到達");
}

/// 【文字列属性の生成・転職・gate】player の初期属性 (クラス=戦士) が seed され、authored
/// トリガーが set_attribute で転職 (戦士→魔法剣士) し、AttributeIs gate がそれを縛る。
/// クラスは第4の可変状態 (flags/stats/skills の隣)。書き換えはトリガー専権。
#[test]
fn attribute_seed_trigger_rewrite_and_gate() {
    let yaml = r#"
title: t
start: room
initial_attributes: { クラス: 戦士 }
allowed_flags: [awakened]
triggers:
  - id: awaken
    when: { kind: flag_is, key: awakened, value: true }
    effects: [ { op: set_attribute, entity: player, key: クラス, value: 魔法剣士 } ]
    narration: 剣に魔力が宿った。
goals:
  - id: mage_knight
    when: { kind: attribute_is, entity: player, key: クラス, value: 魔法剣士 }
    narration: 魔法剣士として歩み出す。
locations:
  room: { description: 部屋, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "宣言済みキーへの set_attribute は健全");
    let mut s = sc.initial_state(1);
    assert_eq!(s.attribute_of(PLAYER, "クラス"), "戦士", "初期属性が seed される");
    assert_eq!(sc.reached_goal(&s), None, "転職前は未到達");

    // 覚醒フラグを立てる (LLM の正規 op) → トリガーが転職を起こす。
    let out = apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "awakened".into(), value: true }]))
        .expect("フラグは立てられる");
    assert!(out.fired.iter().any(|f| f.id == "awaken"), "トリガーが転職を起こす");
    assert_eq!(s.attribute_of(PLAYER, "クラス"), "魔法剣士", "トリガーで属性が書き換わる");
    assert_eq!(sc.reached_goal(&s).map(|g| g.id.as_str()), Some("mage_knight"), "AttributeIs gate を越えて到達");
}

/// 【クラス捏造遮断】LLM が set_attribute でクラスをその場で書き換えようとしても却下される
/// (GrantSkill と同型のメアリー・スー遮断)。
#[test]
fn llm_proposed_set_attribute_is_rejected() {
    let yaml = r#"
title: t
start: room
initial_attributes: { クラス: 戦士 }
allowed_flags: []
goal: { kind: always }
locations:
  room: { description: 部屋, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let mut s = sc.initial_state(1);
    let delta = d(vec![StateOp::SetAttribute {
        entity: PLAYER.into(),
        key: "クラス".into(),
        value: "勇者".into(),
    }]);
    match adjudicate(&s, &sc, &delta) {
        Verdict::Reject { reasons } => assert!(
            reasons.iter().any(|r| matches!(r, RejectReason::AttributeSetNotAllowed { key, .. } if key == "クラス")),
            "AttributeSetNotAllowed で却下されるべき"
        ),
        Verdict::Accept => panic!("LLM の set_attribute は却下されるべき"),
    }
    assert!(apply(&mut s, &sc, &delta).is_err(), "却下デルタは適用されない");
    assert_eq!(s.attribute_of(PLAYER, "クラス"), "戦士", "却下ならクラスは元のまま");
}

/// 【幻属性遮断】トリガーが未宣言の属性キーに set_attribute すると validate が load 時に弾く。
#[test]
fn validate_rejects_undeclared_attribute_key() {
    let yaml = r#"
title: t
start: room
initial_attributes: { クラス: 戦士 }
allowed_flags: [x]
triggers:
  - id: bad
    when: { kind: flag_is, key: x, value: true }
    effects: [ { op: set_attribute, entity: player, key: 種族, value: エルフ } ]
goal: { kind: always }
locations:
  room: { description: 部屋, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let errs = sc.validate();
    assert!(
        errs.iter().any(|e| matches!(e, crate::spine::ScenarioError::AttributeKeyUndeclared { key, .. } if key == "種族")),
        "未宣言キー '種族' への set_attribute を validate が弾く: {errs:?}"
    );
}

/// 【NPC 数値の entity 明示】NPC の stat を entity 省略 (既定 player) で動かそうとすると、
/// player はその stat を持たないので UnknownStat で却下され、理由が**どの entity か**を名指す
/// (self-repair が「player でなく moka」と気づける = 「NPC の好感度が上がらない」の接地)。
#[test]
fn unknown_stat_reason_names_the_entity() {
    let yaml = r#"
title: t
start: room
characters:
  moka: { name: モカ, stats: { 好感度: { initial: 10, min: 0, max: 100 } } }
allowed_flags: []
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let s = sc.initial_state(1);
    // entity 省略 = player に好感度を当てる → player は持たない → UnknownStat(entity=player)。
    let delta = d(vec![StateOp::AdjustStat { entity: PLAYER.into(), key: "好感度".into(), delta: 5 }]);
    match adjudicate(&s, &sc, &delta) {
        Verdict::Reject { reasons } => assert!(
            reasons.iter().any(|r| matches!(r, RejectReason::UnknownStat { entity, key } if entity == "player" && key == "好感度")),
            "UnknownStat が entity=player を名指すべき: {reasons:?}"
        ),
        Verdict::Accept => panic!("player は好感度を持たないので却下されるべき"),
    }
    // entity=moka なら受理され、好感度が上がる。
    let ok = d(vec![StateOp::AdjustStat { entity: "moka".into(), key: "好感度".into(), delta: 5 }]);
    assert!(matches!(adjudicate(&s, &sc, &ok), Verdict::Accept), "entity=moka なら受理");
}
