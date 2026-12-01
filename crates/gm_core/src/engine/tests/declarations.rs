//! 宣言の parse と検証 (秘匿属性・場所の表示名・配役・hidden / internal・party・not gate・goal)。

use super::*;

/// 【本人未知の秘匿 (2026-07-08)】`hidden_attributes` は**当人にも見えない**属性キー
/// (呪い・自覚のない正体等)。`secret_attributes` (本人分は見える) より一段強い秘匿 —
/// プレイヤー UI は本人分ごと落とし、GM prompt だけが注記付きで見る (提示は harness/app
/// の責務)。engine は宣言を運ぶだけで gate/トリガー評価は不変。キーの宣言必須は secret と同じ。
#[test]
fn hidden_attributes_parse_and_validate_declaration() {
    let yaml = r#"
title: t
start: v
role_assignment: { key: 真の正体, pool: { 吸血鬼: 1, 人間: 1 }, among: [player, alice] }
hidden_attributes: [真の正体]
characters: { alice: { name: A } }
locations: { v: { description: d, items: {}, exits: [] } }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "role_assignment.key の秘匿は健全: {:?}", sc.validate());
    assert!(sc.hidden_attributes.contains("真の正体"));

    // どこにも宣言されていないキーの秘匿は幻属性 → validate が弾く。
    let yaml = r#"
title: t
start: v
hidden_attributes: [幽霊属性]
locations: { v: { description: d, items: {}, exits: [] } }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(
        sc.validate().iter().any(|e| matches!(e,
            crate::spine::ScenarioError::HiddenAttributeUndeclared { key } if key == "幽霊属性")),
        "未宣言キーの秘匿を弾く: {:?}",
        sc.validate()
    );
}

/// 【場所の表示名 (2026-07-08)】`Location.title` = 人間向け表示名 (id=機械用セレクタ /
/// title=表示名 の三層思想、`GoalDef.title`/`flag_titles` と同類)。非検証の提示素材・
/// serde default = 既存 YAML 無改修 (省略時は空で、提示層が id へフォールバック)。
#[test]
fn location_title_parses_and_defaults_empty() {
    let yaml = r#"
title: t
start: v
locations:
  v: { title: 宿屋の広間, description: d, items: {}, exits: [] }
  w: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert_eq!(sc.location("v").unwrap().title, "宿屋の広間", "表示名が読める");
    assert_eq!(sc.location("w").unwrap().title, "", "省略時は空 (後方互換)");
}

/// 【role_assignment の整合性】人数不整合・幻キャラ・重複配布は validate が load 時に弾く。
#[test]
fn validate_rejects_role_assignment_mismatches() {
    // pool 合計 (3) ≠ among 人数 (2)。
    let yaml = r#"
title: t
start: v
role_assignment: { key: 役職, pool: { 人狼: 1, 村人: 2 }, among: [player, alice] }
characters: { alice: { name: A } }
locations: { v: { description: d, items: {}, exits: [] } }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(
        sc.validate().iter().any(|e| matches!(
            e,
            crate::spine::ScenarioError::RoleAssignmentCountMismatch { .. }
        )),
        "人数不整合を弾く: {:?}",
        sc.validate()
    );

    // among に幻キャラ + 重複。
    let yaml = r#"
title: t
start: v
role_assignment: { key: 役職, pool: { 人狼: 1, 村人: 2 }, among: [player, ghost, player] }
characters: { alice: { name: A } }
locations: { v: { description: d, items: {}, exits: [] } }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let errs = sc.validate();
    assert!(
        errs.iter().any(|e| matches!(
            e,
            crate::spine::ScenarioError::RoleAssignmentUnknownEntity { entity } if entity == "ghost"
        )),
        "幻キャラへの配布を弾く: {errs:?}"
    );
    assert!(
        errs.iter().any(|e| matches!(
            e,
            crate::spine::ScenarioError::RoleAssignmentDuplicateEntity { entity } if entity == "player"
        )),
        "重複配布を弾く: {errs:?}"
    );
}

/// 【内部フラグの秘匿 (hidden_flags)】タイマーの armed フラグ (`x_done` 等) のような
/// **変数として使う帳簿フラグ**を提示層 (UI 一覧 / state_brief / 語彙節) から隠す宣言。
/// `hidden_stats` のフラグ版 — engine 非使用・非検証、gate/トリガーは従来どおり効く。
/// キーは `allowed_flags` 宣言必須 (幻フラグの秘匿を load 時に弾く)。
#[test]
fn hidden_flags_parse_and_validate_membership() {
    let yaml = r#"
title: t
start: room
allowed_flags: [x_done, visible_flag]
hidden_flags: [x_done]
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "宣言済みフラグの秘匿は健全");
    assert!(sc.hidden_flags.contains("x_done"));

    let bad = r#"
title: t
start: room
allowed_flags: [real]
hidden_flags: [ghost]
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(bad).unwrap();
    assert!(
        sc.validate().iter().any(|e| matches!(e,
            crate::spine::ScenarioError::HiddenFlagUndeclared { flag } if flag == "ghost")),
        "未宣言フラグの秘匿を validate が弾く: {:?}",
        sc.validate()
    );
}

/// 【internal_* の宣言整合 (2026-07-19 命名整理)】`internal_flags`/`internal_stats` は
/// 「GM もプレイヤーも見ない engine 内部の帳簿」。internal_flags のキーは allowed_flags 宣言必須
/// (hidden_flags と同型)、internal_stats は無検証 (hidden_stats と同型 = stat キーは開集合)。
#[test]
fn internal_flags_and_stats_parse_and_validate() {
    let yaml = r#"
title: t
start: room
allowed_flags: [timer_armed, visible_flag]
internal_flags: [timer_armed]
internal_stats: [timer_stamp]
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "宣言済みの帳簿は健全: {:?}", sc.validate());
    assert!(sc.internal_flags.contains("timer_armed"));
    assert!(sc.internal_stats.contains("timer_stamp"), "internal_stats は無検証で任意キー可");

    let bad = r#"
title: t
start: room
allowed_flags: [real]
internal_flags: [ghost]
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(bad).unwrap();
    assert!(
        sc.validate().iter().any(|e| matches!(e,
            crate::spine::ScenarioError::InternalFlagUndeclared { flag } if flag == "ghost")),
        "未宣言フラグの帳簿指定を validate が弾く: {:?}",
        sc.validate()
    );
}

/// 【表示名の宣言整合】`flag_titles` の幻フラグは validate が load 時に弾く (flag_hints と同型)。
#[test]
fn validate_rejects_undeclared_flag_title() {
    let yaml = r#"
title: t
start: room
allowed_flags: [real]
flag_titles: { ghost: 幽霊フラグ }
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(
        sc.validate().iter().any(|e| matches!(e,
            crate::spine::ScenarioError::FlagTitleUndeclared { flag } if flag == "ghost")),
        "未宣言フラグへの表示名を validate が弾く: {:?}",
        sc.validate()
    );
}

/// 【spec 23 (b) party gate】パーティのロスターの誰か (主人公 + companion) が持てば
/// `has_item entity=party` は真。所持を集約せず問いを集団化する = プレイヤーの持ち替え作業が要らない。
#[test]
fn party_gate_resolves_across_roster() {
    let yaml = r#"
title: t
start: room
party: [alice]
characters:
  alice:
    name: アリス
    inventory: [鍵]
allowed_flags: []
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: has_item, entity: party, item: 鍵 }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    let s = sc.initial_state(1);
    // ロスターが seed される (companion 群だけ・主人公は走査時に足す)。
    assert_eq!(s.party.iter().map(|e| e.as_str()).collect::<Vec<_>>(), vec!["alice"]);
    // 仲間アリスが鍵を持つ → party gate は真 (集団で問う)。
    assert!(crate::Gate::HasItem { entity: "party".into(), item: "鍵".into() }.eval(&s, &sc));
    // 主人公は持っていない → player 既定の gate は偽 (「仲間の鍵が gate に見えない」穴の再現)。
    assert!(!crate::Gate::HasItem { entity: "player".into(), item: "鍵".into() }.eval(&s, &sc));
    // goal (has_item entity=party) は既に成立 = 扉が開く (持ち替え無し)。
    assert!(is_goal(&s, &sc));
}

/// 【spec 23 (b) party 検査】幻の仲間 (characters 未宣言) と予約語 "party" を validate が弾く。
#[test]
fn validate_rejects_phantom_party_member_and_reserved_name() {
    let phantom = Scenario::from_yaml(
        r#"
title: t
start: room
party: [bob]
characters: { alice: { name: アリス } }
allowed_flags: []
locations: { room: { description: d, items: {}, exits: [] } }
goal: { kind: always }
"#,
    )
    .unwrap();
    assert!(
        phantom.validate().iter().any(|e| matches!(e,
            crate::spine::ScenarioError::PartyMemberUnknown { entity } if entity == "bob")),
        "幻の party メンバーを弾く: {:?}",
        phantom.validate()
    );

    let reserved = Scenario::from_yaml(
        r#"
title: t
start: room
characters: { party: { name: パーティ } }
allowed_flags: []
locations: { room: { description: d, items: {}, exits: [] } }
goal: { kind: always }
"#,
    )
    .unwrap();
    assert!(
        reserved
            .validate()
            .iter()
            .any(|e| matches!(e, crate::spine::ScenarioError::ReservedPartyEntity)),
        "予約語 party を id にしたキャラを弾く: {:?}",
        reserved.validate()
    );
}

/// 【not gate】否定の組み合わせ子。任意の gate を否定でき、all/any とネストできる。
/// ユーザー実ケース: player_room にいて、かつライブチケットを持っていない。
#[test]
fn not_gate_negates_inner_and_nests() {
    let yaml = r#"
title: t
start: player_room
allowed_flags: []
locations:
  player_room: { description: d, items: {}, exits: [] }
goal:
  kind: all
  of:
    - { kind: location_is, at: player_room }
    - { kind: not, of: { kind: has_item, entity: player, item: ライブチケット } }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    let mut s = sc.initial_state(1);
    // チケット未所持 → not(has_item)=true → all=true → goal 到達。
    assert!(is_goal(&s, &sc), "未所持なら goal (player_room ∧ ¬チケット)");
    // チケットを持つと not=false → goal から外れる。
    s.add_to_inventory("player", "ライブチケット");
    assert!(!is_goal(&s, &sc), "所持で not=false → goal から外れる");
}

/// 【not gate lint】scan_gate は not の中の幻 location も再帰で拾う。
#[test]
fn lint_recurses_into_not_gate() {
    let yaml = r#"
title: t
start: room
allowed_flags: []
locations:
  room: { description: d, items: {}, exits: [] }
challenges:
  c:
    sides: 6
    dc: 3
    requires: { kind: not, of: { kind: location_is, at: 幻の間 } }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(
        sc.lints().iter().any(|e| matches!(e,
            crate::spine::ScenarioError::UnknownLocationInGate { at, .. } if at == "幻の間")),
        "not の中の幻 location を lint が拾う: {:?}",
        sc.lints()
    );
}

/// 【整合性】goal も goals も無いシナリオ (勝利条件不在) は validate で弾く。
#[test]
fn validate_rejects_scenario_with_no_goal() {
    let yaml = r#"
title: goalless
start: room
allowed_flags: []
locations:
  room: { description: x, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).expect("goal/goals 無しでもパースは通る (整合性は別検査)");
    assert!(
        sc.validate().iter().any(|e| matches!(e, crate::spine::ScenarioError::NoGoal)),
        "goal も goals も無いシナリオは validate で弾く"
    );
}
