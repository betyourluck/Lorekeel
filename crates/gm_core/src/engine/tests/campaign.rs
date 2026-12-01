//! campaign — transition の状態持ち越しと名前つき goal (reached)。

use super::*;

// -------------------------------------------------------------------------
// transition PoC-2a (campaign keystone): 状態を持ち越したまま骨格を差し替える。
// 「密室脱出→森へ、HP/所持品/好感度を保ったまま」。局所フラグは捨て、location は次の start。
// 名前付き goal (reached) は 2b に分離。ここは純粋な状態持ち越し swap のみ。
// -------------------------------------------------------------------------

const VILLAGE: &str = r#"
title: 村
start: square
initial_stats: { hp: 10 }
initial_skills: [tracking]
global_flags: [met_alice]
allowed_flags: [met_alice, door_open]
characters:
  alice:
    name: アリス
    stats: { 好感度: { initial: 0, min: 0, max: 100 } }
locations:
  square:
    description: 村の広場。
    items: { lantern: { kind: always } }
    exits: []
goal: { kind: always }
"#;

const FOREST: &str = r#"
title: 森
start: forest_entrance
initial_stats: { hp: 10, stamina: 5 }
allowed_flags: [campfire_lit]
locations:
  forest_entrance:
    description: 森の入口。
    items: {}
    exits: []
goal: { kind: always }
"#;

/// 【状態持ち越し swap】村で進めた状態が森へ運ばれる。global は残り、局所は消え、場所はリセット。
#[test]
fn transition_carries_state_drops_local_flags() {
    let village = Scenario::from_yaml(VILLAGE).expect("village yaml");
    let forest = Scenario::from_yaml(FOREST).expect("forest yaml");
    assert!(village.validate().is_empty() && forest.validate().is_empty());

    // 村で状態を進める: hp を減らし、ランタンを拾い、アリスの好感度を上げ、両フラグを立てる。
    let mut prev = village.initial_state(7);
    apply(&mut prev, &village, &d(vec![StateOp::AdjustStat { entity: PLAYER.into(), key: "hp".into(), delta: -3 }])).unwrap();
    apply(&mut prev, &village, &d(vec![StateOp::AddItem { item: "lantern".into() }])).unwrap();
    apply(&mut prev, &village, &d(vec![StateOp::AdjustStat { entity: "alice".into(), key: "好感度".into(), delta: 40 }])).unwrap();
    apply(&mut prev, &village, &d(vec![StateOp::SetFlag { key: "met_alice".into(), value: true }])).unwrap();
    apply(&mut prev, &village, &d(vec![StateOp::SetFlag { key: "door_open".into(), value: true }])).unwrap();
    assert_eq!(prev.stat("hp"), 7);

    // 森へ遷移 (状態を持ち越し、骨格だけ差し替え)。
    let s = forest.transition(&prev, &village);

    assert_eq!(s.location, "forest_entrance", "場所は次モジュールの start にリセット");
    assert_eq!(s.stat("hp"), 7, "数値は持ち越し (森の initial 10 を上書き)");
    assert_eq!(s.stat("stamina"), 5, "次モジュールの新規 stat は初期化される");
    assert!(s.has_item(PLAYER, "lantern"), "所持品は持ち越し");
    assert!(s.has_skill(PLAYER, "tracking"), "能力は持ち越し");
    assert_eq!(s.stat_of("alice", "好感度"), 40, "NPC の数値も持ち越し (忘れない GM)");
    assert_eq!(s.flags.get("met_alice"), Some(&true), "global フラグは持ち越し");
    assert_eq!(s.flags.get("door_open"), None, "局所フラグは捨てる (再訪で復活しない最小形)");
    assert!(s.fired.is_empty(), "発火済みトリガーはリセット (次モジュールの反応は新規)");
}

/// 【load 時参照整合】global_flags が allowed_flags に無ければ validate が弾く。
#[test]
fn validate_rejects_undeclared_global_flag() {
    let yaml = r#"
title: bad
start: room
allowed_flags: []
global_flags: [ghost_world_flag]
locations:
  room: { description: x, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).expect("パースは通る");
    assert!(
        sc.validate().iter().any(|e| matches!(
            e,
            crate::spine::ScenarioError::GlobalFlagUndeclared { flag } if flag == "ghost_world_flag"
        )),
        "未宣言の global_flag は validate で検出されるべき"
    );
}

// -------------------------------------------------------------------------
// PoC-2b (reached / 名前付き goal): spine の尾を閉じる。
// 大失敗フラグ → どのエンディング(GoalId)に着いたか → それが次モジュールの分岐セレクタ。
// 後方互換: goal(単一) はそのまま、goals(名前付き) は任意追加。
// -------------------------------------------------------------------------

const BRANCHING: &str = r#"
title: 分岐の引き出し
start: study
initial_stats: { str: 2 }
allowed_flags: [fumble_drawer, drawer_jammed, drawer_opened]
challenges:
  drawer_pick:
    stat: str
    sides: 6
    dc: 5
    tiers:
      crit_fail: { natural: min, flag: fumble_drawer }
triggers:
  - id: drawer_jam
    when: { kind: flag_is, key: fumble_drawer, value: true }
    effects: [ { op: set_flag, key: drawer_jammed, value: true } ]
    narration: 工具が折れ、引き出しは固まった。
goals:
  - id: jammed_ending
    when: { kind: flag_is, key: drawer_jammed, value: true }
  - id: opened_ending
    when: { kind: flag_is, key: drawer_opened, value: true }
locations:
  study: { description: 書斎, items: {}, exits: [] }
"#;

/// 【分岐セレクタ】大失敗 → fumble_drawer → trigger → drawer_jammed → reached() が jammed_ending を選ぶ。
/// この GoalId が次モジュールの transition 分岐セレクタになる (spine の尾)。
#[test]
fn reached_selects_named_goal_from_fumble_branch() {
    let sc = Scenario::from_yaml(BRANCHING).expect("branching yaml");
    assert!(sc.validate().is_empty(), "goals だけ (goal 無し) でも健全");
    let mut s = sc.initial_state(19); // 1d6 → natural 1
    assert_eq!(sc.reached(&s), None, "開始時はどのエンディングにも未到達");

    apply(
        &mut s,
        &sc,
        &d(vec![StateOp::AttemptChallenge {
            entity: PLAYER.into(),
            challenge: "drawer_pick".into(),
        }]),
    )
    .unwrap();

    assert_eq!(s.flags.get("drawer_jammed"), Some(&true), "大失敗→fumble→trigger→drawer_jammed");
    assert_eq!(
        sc.reached(&s).as_deref(),
        Some("jammed_ending"),
        "大失敗が jammed_ending を選ぶ=分岐セレクタ (opened_ending ではない)"
    );
    assert!(is_goal(&s, &sc), "named goal 到達でも is_goal は true (後方互換)");
}

/// 【後方互換】単一 goal のシナリオも reached に既定 GoalId で乗る。既存 is_goal は不変。
#[test]
fn reached_falls_back_to_single_goal() {
    let sc = scenario(); // locked_room: goal=location_is corridor, goals 無し
    let mut s = fresh(&sc);
    assert_eq!(sc.reached(&s), None, "未クリア時は None");
    apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "drawer_opened".into(), value: true }])).unwrap();
    apply(&mut s, &sc, &d(vec![StateOp::AddItem { item: "rusty_key".into() }])).unwrap();
    apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "door_unlocked".into(), value: true }])).unwrap();
    apply(&mut s, &sc, &d(vec![StateOp::Move { to: "corridor".into() }])).unwrap();
    assert!(sc.reached(&s).is_some(), "単一 goal も既定 GoalId で reached に乗る");
    assert!(is_goal(&s, &sc), "is_goal は reached 経由でも従来通り true");
}

/// 【HP0=死を goal に / どの goal か + 結末ナレーション】`StatAtMost` で hp≤0 を勝敗条件に書け、
/// `reached_goal` が到達した GoalDef (id + narration) を返す。複数 goal の識別と結末の語り。
#[test]
fn stat_at_most_death_goal_surfaces_id_and_narration() {
    let yaml = r#"
title: t
start: room
initial_stats: { hp: 10 }
allowed_flags: [escaped]
goals:
  - id: defeated
    when: { kind: stat_at_most, entity: player, key: hp, value: 0 }
    narration: あなたは力尽き、視界が暗転した。
  - id: escaped
    when: { kind: flag_is, key: escaped, value: true }
    narration: 扉を抜け、外の光を浴びた。
locations:
  room: { description: 部屋, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "death/escaped goal 込みで健全");
    let mut s = sc.initial_state(1);
    assert_eq!(sc.reached_goal(&s), None, "開始時はどの goal も未到達");

    // hp を 0 へ削る (10 減 → 0 クランプ)。StatAtMost(hp,0) が真化。
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat {
        entity: PLAYER.into(),
        key: "hp".into(),
        delta: -10,
    }])).unwrap();
    assert_eq!(s.stat_of(PLAYER, "hp"), 0, "hp は 0 クランプ");

    let g = sc.reached_goal(&s).expect("hp≤0 で defeated に到達");
    assert_eq!(g.id, "defeated", "どの goal に達したか (StatAtMost が効く)");
    assert_eq!(g.narration, "あなたは力尽き、視界が暗転した。", "結末のナレーション");
    // reached (GoalId) も同じ goal を選ぶ (後方互換の selector)。
    assert_eq!(sc.reached(&s).as_deref(), Some("defeated"));
}

/// 【goal の title / hint / visible — プレイヤー向け提示素材】`GoalDef.title` は目標一覧の
/// 表示名 (id はスペース等を避ける機械用セレクタゆえ、人間向けの文はこちら)、`hint` は
/// 「何をすればだいたい行けるか」の道しるべ (narration の入口版)、`visible: false` は
/// **隠しゴール** (到達するまで目標一覧に出さない・到達判定 reached は不変で効く)。
/// いずれも authored・非検証、engine は不解釈で提示層が扱う。省略時は
/// title/hint 空・visible true (既存 YAML は無改修、title 空は id 表示)。
#[test]
fn goal_title_hint_visible_parse_and_default() {
    let yaml = r#"
title: t
start: room
allowed_flags: [escaped, hidden_exit]
goals:
  - id: escaped
    when: { kind: flag_is, key: escaped, value: true }
    title: 正面からの脱出
    hint: 鍵を探して正面の扉を開ける
    narration: 扉を抜けた。
  - id: secret
    when: { kind: flag_is, key: hidden_exit, value: true }
    visible: false
locations:
  room: { description: 部屋, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "title/hint/visible 込みで健全");
    assert_eq!(sc.goals[0].title, "正面からの脱出", "title (表示名) がそのまま乗る");
    assert_eq!(sc.goals[0].hint, "鍵を探して正面の扉を開ける", "hint がそのまま乗る");
    assert!(sc.goals[0].visible, "visible 省略時は true (既存 YAML 無改修で全 goal 表示)");
    assert_eq!(sc.goals[1].title, "", "title 省略時は空 (提示層が id へフォールバック)");
    assert_eq!(sc.goals[1].hint, "", "hint 省略時は空 (後方互換・既存 YAML 無改修)");
    assert!(!sc.goals[1].visible, "visible: false = 隠しゴール (提示層が一覧から外す)");

    // 隠しゴールでも到達判定 (reached) は不変で効く = visible は純粋に提示層の宣言。
    let mut s = sc.initial_state(1);
    apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "hidden_exit".into(), value: true }]))
        .unwrap();
    assert_eq!(sc.reached(&s).as_deref(), Some("secret"), "隠しゴールも reached には乗る");
}
