//! 数値ステータス — 四則・境界の clamp・キャラ別 stat・主人公の宣言。

use super::*;

// =========================================================================
// 数値ステータス PoC: 四則演算をエンジンが代行する (LLM は値を持てない)
// =========================================================================

/// 【初期所持品】initial_inventory(主人公) と CharacterDef.inventory(NPC) が
/// initial_state で seed される (「最初から所持」経路。場所から拾う/譲渡/持ち越し以外)。
#[test]
fn initial_state_seeds_inventory_for_player_and_npc() {
    let yaml = concat!(
        "title: t\nstart: room\n",
        "initial_inventory: [chalk, textbook]\n",
        "allowed_flags: []\n",
        "characters:\n  moka:\n    name: モカ\n    inventory: [smartphone]\n",
        "locations:\n  room: { description: d, items: {}, exits: [] }\n",
        "goal: { kind: always }\n"
    );
    let sc = Scenario::from_yaml(yaml).unwrap();
    let s = sc.initial_state(1);
    assert!(s.has_item(PLAYER, "chalk") && s.has_item(PLAYER, "textbook"), "主人公の初期所持");
    assert!(s.has_item("moka", "smartphone"), "NPC の初期所持");
    assert!(!s.has_item(PLAYER, "smartphone"), "NPC の所持は player に混ざらない");
}

/// 初期 stat はシナリオから読まれる。
#[test]
fn stats_load_from_scenario() {
    let sc = trial();
    let s = sc.initial_state(42);
    assert_eq!(s.stat("hp"), 10);
    assert_eq!(s.stat("str"), 12);
    assert_eq!(s.stat("gold"), 0);
    assert_eq!(s.stat("mana"), 0, "未宣言 stat は 0 扱い");
}

/// 【加減】AdjustStat はエンジンが current + delta を計算する。LLM は値を書かない。
#[test]
fn adjust_stat_is_computed_by_engine() {
    let sc = trial();
    let mut s = sc.initial_state(42);
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat { entity: PLAYER.into(), key: "str".into(), delta: 3 }]))
        .expect("宣言済 stat の加算は合法");
    assert_eq!(s.stat("str"), 15, "12 + 3 をエンジンが計算");
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat { entity: PLAYER.into(), key: "gold".into(), delta: 25 }]))
        .expect("加算");
    assert_eq!(s.stat("gold"), 25);
}

/// 【0クランプ】HP は 0 未満にならない。死亡判定 (hp>=1 gate) の土台。
#[test]
fn hp_clamps_at_zero_and_blocks_exit() {
    let sc = trial();
    let mut s = sc.initial_state(42);
    // まず脱出に必要な力をつける。
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat { entity: PLAYER.into(), key: "str".into(), delta: 3 }])).unwrap();
    // 致命の一撃。-100 でも 0 でクランプ (負の HP にならない)。
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat { entity: PLAYER.into(), key: "hp".into(), delta: -100 }])).unwrap();
    assert_eq!(s.stat("hp"), 0, "HP は 0 でクランプ");
    // str は足りるが hp=0 なので脱出 gate (hp>=1) を満たせない = 死んでいては出られない。
    let v = adjudicate(&s, &sc, &d(vec![StateOp::Move { to: "hall".into() }]));
    assert!(!v.is_accept(), "hp=0 では hall へ出られない");
}

/// 【乗除】ScaleStat はエンジンが current * num / den を計算する。
#[test]
fn scale_stat_multiplies_and_divides() {
    let sc = trial();
    let mut s = sc.initial_state(42);
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat { entity: PLAYER.into(), key: "gold".into(), delta: 10 }])).unwrap();
    // ×2: 報酬を倍に。
    apply(&mut s, &sc, &d(vec![StateOp::ScaleStat { entity: PLAYER.into(), key: "gold".into(), num: 2, den: 1 }])).unwrap();
    assert_eq!(s.stat("gold"), 20, "10 × 2 をエンジンが計算");
    // ÷2: 半減。
    apply(&mut s, &sc, &d(vec![StateOp::ScaleStat { entity: PLAYER.into(), key: "gold".into(), num: 1, den: 2 }])).unwrap();
    assert_eq!(s.stat("gold"), 10, "20 / 2 をエンジンが計算");
}

/// 【ゼロ除算ガード】den=0 はエンジンが却下する。LLM は /0 で壊せない。state 無傷。
#[test]
fn divide_by_zero_is_rejected() {
    let sc = trial();
    let mut s = sc.initial_state(42);
    let before = s.stat("gold");
    let v = adjudicate(&s, &sc, &d(vec![StateOp::ScaleStat { entity: PLAYER.into(), key: "gold".into(), num: 1, den: 0 }]));
    match v {
        Verdict::Reject { reasons } => assert!(reasons
            .iter()
            .any(|r| matches!(r, RejectReason::DivideByZero { key } if key == "gold"))),
        Verdict::Accept => panic!("ゼロ除算を受理してはならない"),
    }
    let r = apply(&mut s, &sc, &d(vec![StateOp::ScaleStat { entity: PLAYER.into(), key: "gold".into(), num: 1, den: 0 }]));
    assert!(r.is_err(), "apply も却下する");
    assert_eq!(s.stat("gold"), before, "却下では state 無傷");
}

/// 【未宣言 stat の遮断】シナリオに無い stat は作れない (幻ステータス却下)。
#[test]
fn unknown_stat_is_rejected() {
    let sc = trial();
    let s = sc.initial_state(42);
    let v = adjudicate(&s, &sc, &d(vec![StateOp::AdjustStat { entity: PLAYER.into(), key: "mana".into(), delta: 9000 }]));
    match v {
        Verdict::Reject { reasons } => assert!(reasons
            .iter()
            .any(|r| matches!(r, RejectReason::UnknownStat { key, .. } if key == "mana"))),
        Verdict::Accept => panic!("未宣言 stat の操作を受理してはならない"),
    }
}

/// 【数値 gate × 正規プレイ】鍛えて力 15 にしてから扉を押すと脱出できる。
#[test]
fn train_then_exit_reaches_goal() {
    let sc = trial();
    let mut s = sc.initial_state(42);
    assert!(!is_goal(&s, &sc));
    // 力 12 のままでは押せない。
    assert!(!adjudicate(&s, &sc, &d(vec![StateOp::Move { to: "hall".into() }])).is_accept());
    // 鍛錬して 12 → 15。
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat { entity: PLAYER.into(), key: "str".into(), delta: 3 }])).unwrap();
    // 今度は押せる。
    apply(&mut s, &sc, &d(vec![StateOp::Move { to: "hall".into() }]))
        .expect("str>=15 かつ hp>=1 なら脱出できる");
    assert!(is_goal(&s, &sc), "goal (hall) 到達");
}

// -------------------------------------------------------------------------
// キャラ別ステータス PoC: 数値が entity ごとに紐づく (外部キャラ定義から)
// -------------------------------------------------------------------------

/// キャラ定義ファイルから各 entity の初期 stat が読まれる。
#[test]
fn character_stats_load_from_scenario() {
    let sc = route();
    let s = sc.initial_state(7);
    assert_eq!(s.stat_of("alice", "好感度"), 0);
    assert_eq!(s.stat_of("player", "好感度"), 0, "player は alice と別の数値空間");
}

/// 【entity 指定】好感度はアリスに紐づく。player の同名 stat とは別物。
#[test]
fn adjust_targets_named_entity() {
    let sc = route();
    let mut s = sc.initial_state(7);
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat {
        entity: "alice".into(),
        key: "好感度".into(),
        delta: 30,
    }]))
    .expect("アリスの好感度は宣言済");
    assert_eq!(s.stat_of("alice", "好感度"), 30);
    assert_eq!(s.stat_of("player", "好感度"), 0, "player には影響しない");
}

/// 【境界】好感度は宣言された上限 100 でクランプされる。
#[test]
fn affection_clamps_at_declared_max() {
    let sc = route();
    let mut s = sc.initial_state(7);
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat {
        entity: "alice".into(),
        key: "好感度".into(),
        delta: 200,
    }]))
    .unwrap();
    assert_eq!(s.stat_of("alice", "好感度"), 100, "max=100 でクランプ");
}

/// 【未宣言の遮断】alice が持たない stat / 未知の entity は却下。
#[test]
fn unknown_stat_or_entity_is_rejected() {
    let sc = route();
    let s = sc.initial_state(7);
    // alice は mana を宣言していない。
    assert!(!adjudicate(&s, &sc, &d(vec![StateOp::AdjustStat {
        entity: "alice".into(),
        key: "mana".into(),
        delta: 1,
    }]))
    .is_accept());
    // ghost という entity は存在しない (何も宣言していない)。
    assert!(!adjudicate(&s, &sc, &d(vec![StateOp::AdjustStat {
        entity: "ghost".into(),
        key: "好感度".into(),
        delta: 1,
    }]))
    .is_accept());
}

/// 【キャラ別数値 gate】アリスの好感度 50 で goal 到達。
#[test]
fn affection_gate_reaches_goal() {
    let sc = route();
    let mut s = sc.initial_state(7);
    assert!(!is_goal(&s, &sc));
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat {
        entity: "alice".into(),
        key: "好感度".into(),
        delta: 50,
    }]))
    .unwrap();
    assert!(is_goal(&s, &sc), "alice の好感度 >= 50 で goal");
}

/// 【player stat の境界つき宣言 (2026-07-20)】`initial_stats` が素の数値と
/// `{ initial, min, max }` の両受けに — 従来形は無改修で挙動不変 (min 0・max なし)、
/// 境界つきは SAN 上限 99 / 借金 (負の min) が書ける。clamp は adjust/scale/roll_stat の
/// 全経路に効く (stat_bounds が player 宣言を読む)。
#[test]
fn player_stat_bounds_via_initial_stats_decl() {
    let yaml = r#"
title: t
start: room
initial_stats:
  hp: 10
  SAN: { initial: 60, min: 0, max: 99 }
  "所持金": { initial: 100, min: -500 }
allowed_flags: []
goal: { kind: flag_is, key: never, value: true }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty());
    let mut s = sc.initial_state(1);
    assert_eq!(s.stat_of(PLAYER, "hp"), 10, "従来形は従来どおり");
    assert_eq!(s.stat_of(PLAYER, "SAN"), 60, "境界つきは initial で seed");

    // 上限: SAN +50 は 99 で頭打ち (回復イベントの青天井を防ぐ)。
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat {
        entity: PLAYER.into(), key: "SAN".into(), delta: 50,
    }])).unwrap();
    assert_eq!(s.stat_of(PLAYER, "SAN"), 99, "宣言 max で clamp");

    // 負の下限: 所持金 -400 → -300 (既定 0 でなく宣言 min -500 まで下がれる)。
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat {
        entity: PLAYER.into(), key: "所持金".into(), delta: -400,
    }])).unwrap();
    assert_eq!(s.stat_of(PLAYER, "所持金"), -300, "負の min が効く (借金)");
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat {
        entity: PLAYER.into(), key: "所持金".into(), delta: -400,
    }])).unwrap();
    assert_eq!(s.stat_of(PLAYER, "所持金"), -500, "宣言 min で clamp");

    // 従来形 (hp) は max なしのまま = 挙動不変。
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat {
        entity: PLAYER.into(), key: "hp".into(), delta: 100,
    }])).unwrap();
    assert_eq!(s.stat_of(PLAYER, "hp"), 110, "従来形に上限は生えない (後方互換)");
}
