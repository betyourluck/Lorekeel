//! challenge — 大失敗の帰結フラグ・effects の原子適用・確定行動・効果からの判定起動。

use super::*;

// -------------------------------------------------------------------------
// fumble-as-trigger PoC-1: authored challenge の大失敗(natural 1)が宣言済フラグを
// 直書きし、それを gate にした既存トリガーが同じ適用内で発火する。
// tier/flag は authored、LLM は challenge を「選ぶ」だけ (帰結を持てない=閉世界)。
// -------------------------------------------------------------------------

/// 【fumble-as-trigger】大失敗(natural 1) → engine が authored flag 直書き → trigger 発火 → goal。
#[test]
fn attempt_challenge_crit_fail_sets_flag_and_fires_trigger() {
    let sc = fumble();
    assert!(sc.validate().is_empty(), "正しいシナリオは validate を通る");
    let mut s = sc.initial_state(19); // seed 19 → 1d6 初回が natural 1
    assert!(!is_goal(&s, &sc));

    let out = apply(
        &mut s,
        &sc,
        &d(vec![StateOp::AttemptChallenge {
            entity: PLAYER.into(),
            challenge: "drawer_pick".into(),
        }]),
    )
    .expect("authored challenge への挑戦は合法");

    // 出目と tier (engine が裁く)。
    assert_eq!(out.checks.len(), 1);
    let c = &out.checks[0];
    assert_eq!(c.roll, 1, "seed 19 で 1d6 は natural 1");
    assert_eq!(c.tier.as_deref(), Some("crit_fail"), "natural min → crit_fail tier");
    assert!(!c.success, "1+2=3 < dc5 なので判定自体は失敗");

    // 帰結: authored flag が engine 直書きで立ち、それを gate にした trigger が同一適用で発火。
    assert_eq!(
        s.flags.get("fumble_drawer"),
        Some(&true),
        "engine が authored 定義から fumble_drawer を直書き (LLM 経路でない)"
    );
    assert!(
        out.fired.iter().any(|f| f.id == "drawer_jam"),
        "fumble_drawer を gate にした既存トリガーが発火する"
    );
    assert!(is_goal(&s, &sc), "trigger が drawer_jammed を立て goal 到達 (失敗が分岐になった)");
}

/// 【閉世界】宣言されていない challenge には挑めない (幻チャレンジ遮断)。
#[test]
fn attempt_unknown_challenge_is_rejected() {
    let sc = fumble();
    let s = sc.initial_state(19);
    let v = adjudicate(
        &s,
        &sc,
        &d(vec![StateOp::AttemptChallenge {
            entity: PLAYER.into(),
            challenge: "teleport".into(), // 未宣言
        }]),
    );
    match v {
        Verdict::Reject { reasons } => assert!(reasons.iter().any(
            |r| matches!(r, RejectReason::UnknownChallenge { challenge } if challenge == "teleport")
        )),
        Verdict::Accept => panic!("未宣言 challenge への挑戦を受理してはならない"),
    }
}

/// 【非クリティカル】natural min/max でなければ tier は付かず、帰結フラグも立たない。
#[test]
fn attempt_challenge_non_crit_sets_no_flag() {
    let sc = fumble();
    let mut s = sc.initial_state(42); // seed 42 → 1d6 は 1 でも 6 でもない
    let out = apply(
        &mut s,
        &sc,
        &d(vec![StateOp::AttemptChallenge {
            entity: PLAYER.into(),
            challenge: "drawer_pick".into(),
        }]),
    )
    .unwrap();
    let c = &out.checks[0];
    assert!(c.roll != 1 && c.roll != 6, "natural でない出目 (seed 42)");
    assert_eq!(c.tier, None, "natural でなければ tier 無し");
    assert_eq!(s.flags.get("fumble_drawer"), None, "帰結フラグは立たない");
    assert!(out.fired.is_empty(), "トリガー発火なし");
}

/// 【load 時参照整合】challenge の tier flag が allowed_flags に無ければ validate が弾く
/// (engine が幻参照のフラグを立てる経路を作らせない)。
#[test]
fn validate_rejects_undeclared_tier_flag() {
    let yaml = r#"
title: bad
start: room
allowed_flags: []
challenges:
  bad_check:
    stat: str
    sides: 6
    dc: 5
    tiers:
      crit_fail: { natural: min, flag: ghost_flag }
locations:
  room:
    description: x
    items: {}
    exits: []
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).expect("パースは通る (整合性検査は別工程)");
    let errs = sc.validate();
    assert!(
        errs.iter().any(|e| matches!(
            e,
            crate::spine::ScenarioError::ChallengeFlagUndeclared { flag, .. } if flag == "ghost_flag"
        )),
        "未宣言の tier flag は validate で検出されるべき"
    );
}

/// 【challenge の直接効果 (effects)】on_success/on_failure/tier に `effects: [StateOp]` を
/// 書けば、帰結の機械効果 (stat/attribute/スキル等) をフラグ+トリガーの2点セット無しで
/// **同一 apply 内に原子適用**できる。authored 専権 — LLM は challenge を「選ぶ」だけで
/// 帰結を持てない閉世界は不変 (trigger effects と同じ信頼モデル)。通常成否と極 (tier) の
/// effects は併存する (フラグと同じ)。
#[test]
fn challenge_effects_apply_stats_and_attributes_atomically() {
    let yaml = r#"
title: t
start: room
initial_stats: { hp: 10, str: 5 }
initial_attributes: { 状態: 健康 }
allowed_flags: [ぶつけた, 押し開けた]
challenges:
  slam_fail:
    sides: 1
    dc: 2
    on_failure:
      flag: ぶつけた
      effects:
        - { op: adjust_stat, key: hp, delta: -2 }
    tiers:
      crit_fail:
        natural: min
        effects:
          - { op: set_attribute, key: 状態, value: 打ち身 }
  slam_win:
    sides: 1
    dc: 1
    on_success:
      flag: 押し開けた
      effects:
        - { op: adjust_stat, key: str, delta: 1 }
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    let mut s = sc.initial_state(1);

    // 1d1=1 < DC2 = 失敗 (natural 1 = min で極も併発)。
    apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(),
        challenge: "slam_fail".into(),
    }]))
    .unwrap();
    assert!(s.flag("ぶつけた"), "帰結フラグは従来どおり");
    assert_eq!(s.stat_of(PLAYER, "hp"), 8, "on_failure.effects の adjust_stat が同一 apply で効く");
    assert_eq!(s.attribute_of(PLAYER, "状態"), "打ち身", "tier.effects の set_attribute も併存で効く");

    // 1d1=1 >= DC1 = 成功。
    apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(),
        challenge: "slam_win".into(),
    }]))
    .unwrap();
    assert!(s.flag("押し開けた"));
    assert_eq!(s.stat_of(PLAYER, "str"), 6, "on_success.effects も効く");
}

/// 【spec 21: 確定行動 `resolution: none`】ダイスを振らない challenge。
///
/// **動機は機構の穴**: LLM が authored 効果を起動する経路は `attempt_challenge` しかない。
/// 「set_flag → トリガーが効果を出して**書き戻す**」定石は、書き戻し (`set_flag`) のせいで
/// そのフラグが `authored_only_flags` に落ち、#50 バックストップが真偽どちらも却下する
/// → LLM は二度と起動できない (起点が LLM の時だけリセットが起点の権利を食い潰す)。
/// 確定行動はその穴を塞ぐ = **LLM が起動できる authored 効果の束**。
///
/// 検証: ①判定せず on_success を適用 ②`CheckOutcome` を積まない (🎯 も伏せカードも出ない)
/// ③**RNG を消費しない** (確定行動の有無でダイス列が変わらない = 決定論)
/// ④narration は発火ビート経路で提示される。
#[test]
fn certain_action_applies_outcome_without_rolling() {
    let yaml = r#"
title: t
start: room
initial_stats: { 魅力: 5 }
allowed_flags: [装備中]
challenges:
  equip:
    resolution: none
    description: 【装備する】花冠
    on_success:
      flag: 装備中
      narration: コンの頭に花冠を乗せた。
      effects:
        - { op: adjust_stat, key: 魅力, delta: 3 }
  luck:
    sides: 20
    dc: 10
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());

    let mut s = sc.initial_state(7);
    let out = apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(),
        challenge: "equip".into(),
    }]))
    .unwrap();
    assert!(s.flag("装備中"), "on_success.flag が立つ (専権フラグを engine が書く)");
    assert_eq!(s.stat_of(PLAYER, "魅力"), 8, "on_success.effects が同一 apply で効く");
    assert!(out.checks.is_empty(), "判定していないので CheckOutcome を積まない");
    assert!(
        out.fired.iter().any(|f| f.narration.contains("花冠を乗せた")),
        "結末文は発火ビート経路で提示される: {:?}",
        out.fired
    );

    // RNG 非消費: 確定行動を挟んでも、後続のダイスは挟まなかった場合と同じ出目になる。
    let mut with = sc.initial_state(7);
    apply(&mut with, &sc, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(),
        challenge: "equip".into(),
    }]))
    .unwrap();
    let a = apply(&mut with, &sc, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(),
        challenge: "luck".into(),
    }]))
    .unwrap();
    let mut without = sc.initial_state(7);
    let b = apply(&mut without, &sc, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(),
        challenge: "luck".into(),
    }]))
    .unwrap();
    assert_eq!(a.checks[0].roll, b.checks[0].roll, "確定行動は RNG を消費しない");
}

/// 【spec 21: 動機そのもの】トリガーが書き戻す**専権フラグ**を、LLM が確定行動経由で
/// 立てられる。直接の `set_flag` は #50 バックストップが却下したままで、閉世界は不変
/// (LLM は challenge を「選ぶ」だけで帰結は authored 側にある)。
#[test]
fn certain_action_can_set_authored_only_flags_from_llm() {
    let yaml = r#"
title: t
start: room
initial_stats: { 魅力: 5 }
allowed_flags: [装備中, 効果適用済]
challenges:
  equip:
    resolution: none
    description: 【装備する】花冠
    requires: { kind: flag_is, key: 装備中, value: false }
    on_success:
      flag: 装備中
      narration: 花冠を乗せた。
triggers:
  - id: wear
    when: { kind: flag_is, key: 装備中, value: true }
    effects:
      - { op: adjust_stat, key: 魅力, delta: 3 }
      - { op: set_flag, key: 効果適用済, value: true }
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    // 「効果適用済」はトリガーが書く = 専権。LLM の直接 set_flag は却下される。
    assert!(sc.authored_only_flags().contains("効果適用済"));
    let mut s = sc.initial_state(1);
    assert!(
        matches!(
            adjudicate(&s, &sc, &d(vec![StateOp::SetFlag {
                key: "効果適用済".into(),
                value: true
            }])),
            Verdict::Reject { .. }
        ),
        "専権フラグへの直接 set_flag は却下のまま (閉世界は不変)"
    );
    // 確定行動なら起動できる → トリガーが連鎖して専権フラグと効果が入る。
    apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(),
        challenge: "equip".into(),
    }]))
    .unwrap();
    assert!(s.flag("装備中") && s.flag("効果適用済"), "確定行動 → トリガー連鎖");
    assert_eq!(s.stat_of(PLAYER, "魅力"), 8);
}

/// 【spec 21: 形の検査】確定行動に判定用フィールドを書いたら load 時に弾く
/// (判定が無い以上どれも無意味 — 壊れた宣言を実行経路に乗せない)。
#[test]
fn validate_rejects_dice_fields_on_certain_action() {
    let yaml = r#"
title: t
start: room
initial_stats: { str: 5 }
allowed_flags: [a, b]
challenges:
  bad:
    resolution: none
    sides: 20
    dc: 10
    stat: str
    on_success: { flag: a }
    on_failure: { flag: b }
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let errs = sc.validate();
    assert!(
        errs.iter().any(|e| matches!(e, crate::ScenarioError::CertainActionShape { .. })),
        "sides/dc/stat/on_failure を名指しで弾く: {errs:?}"
    );
}

/// 【spec 21 × spec 09】確定行動は完全に決定論なので**逐次射影に乗る** —
/// 「装備する + 移動する」を 1 ターンに束ねられる (ダイス challenge は帰結が apply 時
/// 確定ゆえ必ずターンを割る、との対比)。
#[test]
fn certain_action_effects_are_projected_in_adjudication() {
    let yaml = r#"
title: t
start: room
allowed_flags: [装備中]
challenges:
  equip:
    resolution: none
    on_success: { flag: 装備中 }
locations:
  room:
    description: d
    items: {}
    exits:
      - to: hall
        gate: { kind: flag_is, key: 装備中, value: true }
  hall: { description: h, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    let s = sc.initial_state(1);
    // 装備 → その帰結フラグが開ける出口へ移動、を同一ターンで束ねられる。
    let bundled = d(vec![
        StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "equip".into() },
        StateOp::Move { to: "hall".into() },
    ]);
    assert!(
        matches!(adjudicate(&s, &sc, &bundled), Verdict::Accept),
        "確定行動の帰結は射影されるので束ねが通る"
    );
}

/// 【トリガーから判定を起こす】トリガー効果の `attempt_challenge` は `apply_ops` 直行なので
/// **ダイスがその場で振られ、帰結スロットまで適用される** — 「罠が発動して回避判定」
/// 「時間経過で襲撃判定」を筋書き側から起こせる (LLM の提案を待たない)。
///
/// engine の改修ゼロで既に成立していた経路だが、台帳に無く誰も固定していなかったので
/// ここで恒久化する (将来 fire_triggers の効果適用を絞ったときに静かに壊れないように)。
/// 併せて **`requires` は評価されない**ことも固定する — トリガー効果は authored 信頼済で
/// 検証を通らないため。同じ challenge を LLM が選べば `ChallengeLocked` で却下される。
#[test]
fn trigger_effects_can_run_a_challenge_bypassing_requires() {
    let yaml = r#"
title: t
start: room
allowed_flags: [踏んだ, 回避, 被弾, 解禁]
initial_stats:
  敏捷: 3
challenges:
  trap_dodge:
    requires: { kind: flag_is, key: 解禁, value: true }
    sides: 20
    dc: 10
    stat: 敏捷
    on_success: { flag: 回避, narration: "身をひねって躱した" }
    on_failure: { flag: 被弾, narration: "矢が肩をかすめた" }
triggers:
  - id: trap
    when: { kind: flag_is, key: 踏んだ, value: true }
    narration: "床板が沈んだ"
    effects:
      - op: attempt_challenge
        entity: player
        challenge: trap_dodge
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    assert!(sc.lints().is_empty(), "既知 id なので lint は出ない: {:?}", sc.lints());

    // LLM が直接選ぶ経路は requires 未達で却下される (authored 専権との対比)。
    let mut s = sc.initial_state(7);
    assert!(
        matches!(
            adjudicate(
                &s,
                &sc,
                &d(vec![StateOp::AttemptChallenge {
                    entity: PLAYER.into(),
                    challenge: "trap_dodge".into(),
                }])
            ),
            Verdict::Reject { .. }
        ),
        "解禁前は LLM から挑めない"
    );

    // トリガー経由なら requires を通らずに振られ、帰結まで確定する。
    let out = apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "踏んだ".into(), value: true }]))
        .expect("受理");
    assert_eq!(out.checks.len(), 1, "トリガーからダイスが振られる: {:?}", out.checks);
    assert!(out.fired.iter().any(|f| f.id == "trap"), "ビートも載る");
    assert!(
        s.flags.get("回避").copied().unwrap_or(false)
            || s.flags.get("被弾").copied().unwrap_or(false),
        "成否どちらかの帰結フラグが立つ: {:?}",
        s.flags
    );
}

/// 【challenge effects の再帰禁止】effects に attempt_challenge を書くと A→A の無限再帰が
/// 組めてしまうため validate が load 時に弾く (連鎖したければ従来どおり flag→トリガー経由)。
#[test]
fn validate_rejects_attempt_challenge_inside_challenge_effects() {
    let yaml = r#"
title: t
start: room
challenges:
  a:
    sides: 1
    dc: 1
    on_success:
      effects:
        - { op: attempt_challenge, challenge: a }
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(
        sc.validate().iter().any(|e| matches!(e,
            crate::spine::ScenarioError::ChallengeEffectRecursive { challenge } if challenge == "a")),
        "challenge effects 内の attempt_challenge を弾く: {:?}",
        sc.validate()
    );
}
