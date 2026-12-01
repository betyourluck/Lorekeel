//! presence — present の宣言・wildcard・volatile・move_character・set_presence。

use super::*;
use crate::engine::apply::apply_ops;

/// 【presence の明示宣言 (spec 04 改訂)】`Location.present` が空 (未宣言含む) なら
/// **誰もいない**。旧「空なら全 characters」フォールバックは廃止 — 「誰もいない場所」を
/// 作るのに全キャラを set_presence false する羽目になるため (ユーザーFB 2026-07-02)。
/// NPC を出したい場所には present を必ず書く。override (set_presence true) は従来どおり
/// 空の場所にも登場させられる。
#[test]
fn empty_present_means_nobody() {
    let yaml = r#"
title: t
start: empty_room
allowed_flags: []
goal: { kind: location_is, at: hall }
characters:
  alice: { name: アリス }
  bob: { name: ボブ }
locations:
  empty_room: { description: 誰もいない部屋, exits: [{ to: hall }] }
  hall: { description: 広間, present: [alice], exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let mut s = sc.initial_state(1);
    assert!(
        sc.present_at(&s).is_empty(),
        "present 未宣言 = 誰もいない (全 characters フォールバックはしない)"
    );
    // 宣言した場所では宣言どおり。
    apply(&mut s, &sc, &d(vec![StateOp::Move { to: "hall".into() }])).unwrap();
    let present = sc.present_at(&s);
    assert!(present.contains("alice") && !present.contains("bob"), "宣言した alice だけ");
    // override は空の場所にも登場させられる (トリガー専権の経路は不変)。
    s.present_overrides.insert("bob".into(), crate::state::PresenceOverride::Persistent(true));
    assert!(sc.present_at(&s).contains("bob"), "override true は base が空でも登場");
}

/// 【present: ["*"] = この場に全員 (2026-07-28, ジオラマ template)】「場所と雰囲気だけ書いた
/// シナリオに、キャラファイルを足せば動く」を文字どおりにするための明示宣言。
///
/// 2026-07-02 に廃した「**空なら**全 characters」の暗黙フォールバックとは別物 — あれは無人の
/// 場所を作るのに全キャラを `set_presence false` する羽目になったから消した。**明示宣言なら
/// 書かない場所は今までどおり無人**なので、その問題は戻らない。
#[test]
fn present_wildcard_means_everyone_here() {
    let yaml = r#"
title: t
start: 居間
allowed_flags: []
goal: { kind: always }
characters:
  yui: { name: ユイ }
  kon: { name: コン }
locations:
  居間: { description: 居間, present: ["*"], exits: [{ to: 物置 }] }
  物置: { description: 物置, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert_eq!(sc.validate(), Vec::new(), "{:?}", sc.validate());
    let mut s = sc.initial_state(1);
    let here = sc.present_at(&s);
    assert!(here.contains("yui") && here.contains("kon"), "全員いる: {here:?}");
    assert!(!here.contains("*"), "sentinel 自身は登場人物にならない: {here:?}");

    // 宣言しない場所は今までどおり無人 (暗黙フォールバックの復活ではない)。
    apply(&mut s, &sc, &d(vec![StateOp::Move { to: "物置".into() }])).unwrap();
    assert!(sc.present_at(&s).is_empty(), "present 未宣言は誰もいないまま");

    // override は土台の上に重なる = 全員から一人だけ退場、が書ける。
    let mut s2 = sc.initial_state(1);
    s2.present_overrides.insert("kon".into(), crate::state::PresenceOverride::Persistent(false));
    let left = sc.present_at(&s2);
    assert!(left.contains("yui") && !left.contains("kon"), "全員 - 一人: {left:?}");

    // "*" をキャラ id にはできない (sentinel と衝突して到達不能なキャラになる)。
    let bad = yaml.replace("  yui: { name: ユイ }", "  \"*\": { name: 罠 }");
    let sc2 = Scenario::from_yaml(&bad).unwrap();
    assert!(
        sc2.validate().iter().any(|e| matches!(e, crate::ScenarioError::ReservedWildcardEntity)),
        "予約語を弾く: {:?}",
        sc2.validate()
    );
}

/// 【presence_is (2026-07-28, ユーザー要望「いないキャラを『〇〇が帰った』と出したくない」)】
/// 「誰々がこの場にいるか」を条件にできる。実効 presence は `Location.present` (scenario 側の
/// 土台) と `present_overrides` (state 側) の合成なので、**state だけを見る gate からは
/// 半分しか見えなかった** — `Gate::eval` に scenario を渡して塞ぐ (state に写すとセーブに
/// 複製が残り、パッケージ更新で作者が present を直しても古いセーブが古い顔ぶれのままになる)。
///
/// 用途の核心は**筋書きのビートを不在のキャラに出させない**こと (退場の語り・別れの挨拶)。
#[test]
fn presence_is_gate_follows_effective_presence() {
    let yaml = r#"
title: t
start: shop
allowed_flags: [見送った]
goal: { kind: flag_is, key: 見送った, value: true }
characters:
  alice: { name: アリス }
  bob: { name: ボブ }
locations:
  shop: { description: 店, present: [alice], exits: [{ to: road }] }
  road: { description: 道, exits: [] }
triggers:
  - id: farewell
    when: { kind: presence_is, entity: alice }
    narration: アリスが手を振って帰っていった。
    effects:
      - { op: set_flag, key: 見送った, value: true }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert_eq!(sc.validate(), Vec::new(), "{:?}", sc.validate());
    let s = sc.initial_state(1);

    // 土台 (Location.present) をそのまま読む。
    let here = crate::Gate::PresenceIs { entity: "alice".into(), present: true };
    let bob = crate::Gate::PresenceIs { entity: "bob".into(), present: true };
    assert!(here.eval(&s, &sc), "宣言された alice は居る");
    assert!(!bob.eval(&s, &sc), "宣言されていない bob は居ない");

    // present: false で「いない」を直接問える (not で包まなくてよい)。
    let bob_absent = crate::Gate::PresenceIs { entity: "bob".into(), present: false };
    assert!(bob_absent.eval(&s, &sc), "不在も直接書ける");

    // 揮発の来訪者にも追従する (立てた場所でだけ真)。
    let mut s2 = sc.initial_state(1);
    // set_presence は authored 専権なので、トリガー効果と同じ apply_ops 直行経路で入れる。
    apply_ops(
        &mut s2,
        &sc,
        &StateDelta::new(
            "",
            vec![StateOp::SetPresence { entity: "bob".into(), present: true, volatile: true }],
        ),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
    );
    assert!(bob.eval(&s2, &sc), "来訪者は居る扱い");
    apply(&mut s2, &sc, &d(vec![StateOp::Move { to: "road".into() }])).unwrap();
    assert!(!bob.eval(&s2, &sc), "場所を離れれば来訪者は消え、gate も偽に戻る");
    assert!(!here.eval(&s2, &sc), "road には alice の宣言が無いので不在");

    // トリガーの when に置ける = 不在のキャラの退場ビートを出さない。
    let mut s3 = sc.initial_state(1);
    let out = apply(&mut s3, &sc, &d(vec![])).unwrap();
    assert!(out.fired.iter().any(|f| f.id == "farewell"), "居るので見送りが発火");

    // 幻のキャラを問う gate は永久に偽 = 死んだ条件。lint が名指しする (load は拒否しない)。
    let broken = yaml.replace("entity: alice", "entity: aliceX");
    let sc2 = Scenario::from_yaml(&broken).unwrap();
    assert!(sc2.validate().is_empty(), "lint は load を拒否しない");
    assert!(
        sc2.lints().iter().any(|l| matches!(l,
            crate::ScenarioError::UnknownEntityInGate { origin, entity }
                if entity == "aliceX" && origin.contains("farewell"))),
        "幻の entity を出所つきで名指し: {:?}",
        sc2.lints()
    );
}

/// 【present の死んだ参照 (2026-11-23、spec 38 Phase B の実測)】場所の `present` に
/// characters / cast に無いキャラを書くと、`present_at` が黙って落とし、そのキャラは
/// **一度も現れない**。AI が組んだ盤面で `present: [genzo]` + `cast` の書き忘れとして出た
/// (層 2 の検査を素通りした)。lint が場所とキャラを名指しする。`"*"` は対象外。
#[test]
fn present_naming_an_unknown_character_is_a_lint() {
    let yaml = r#"
title: t
start: hall
allowed_flags: []
goal: { kind: always }
characters:
  alice: { name: アリス }
locations:
  hall: { description: 広間, present: [alice, genzo], exits: [] }
  yard: { description: 庭, present: ["*"], exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "lint は load を拒否しない: {:?}", sc.validate());
    let s = sc.initial_state(1);
    assert_eq!(sc.present_at(&s).len(), 1, "genzo は落ちて alice だけが居る");
    let lints = sc.lints();
    let hits: Vec<_> = lints
        .iter()
        .filter(|l| matches!(l, crate::ScenarioError::UnknownEntityInPresent { .. }))
        .collect();
    assert_eq!(hits.len(), 1, "宣言済みの alice と \"*\" は名指ししない: {lints:?}");
    assert!(matches!(hits[0],
        crate::ScenarioError::UnknownEntityInPresent { location, entity }
            if location == "hall" && entity == "genzo"));

    // cast に挙げた人物は注入される前提 (シナリオ単体の検分で「cast に加えて」と誤案内しない)。
    let cast = Scenario::from_yaml(&yaml.replace("characters:", "cast: [genzo]\ncharacters:")).unwrap();
    assert!(
        !cast.lints().iter().any(|l| matches!(l, crate::ScenarioError::UnknownEntityInPresent { .. })),
        "{:?}",
        cast.lints()
    );
}

/// 【出口と start の死んだ参照 (2026-11-23、spec 38 Phase B の実測)】AI が温室を別ファイルに
/// 作り、main.yaml には `- to: greenhouse` の出口だけを足した。validate も lint も通り、
/// 遊べば move が受理されて**宣言されていない場所に立つ** (出口も説明文も無いソフトロック)。
/// `start` も同じく検査されていなかった。どちらも lint で名指しする。
#[test]
fn exits_and_start_naming_undeclared_locations_are_lints() {
    let yaml = r#"
title: t
start: hall
allowed_flags: []
goal: { kind: always }
locations:
  hall: { description: 広間, exits: [{ to: yard }, { to: greenhouse }] }
  yard: { description: 庭, exits: [{ to: hall }] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "lint は load を拒否しない: {:?}", sc.validate());
    let lints = sc.lints();
    let exits: Vec<_> = lints
        .iter()
        .filter(|l| matches!(l, crate::ScenarioError::UnknownLocationInExit { .. }))
        .collect();
    assert_eq!(exits.len(), 1, "宣言済みの yard は名指ししない: {lints:?}");
    assert!(matches!(exits[0],
        crate::ScenarioError::UnknownLocationInExit { from, to } if from == "hall" && to == "greenhouse"));
    assert!(!lints.iter().any(|l| matches!(l, crate::ScenarioError::UnknownStartLocation { .. })));

    // move は出口に在れば受理される = 宣言されていない場所に立つ (lint が要る理由)。
    let mut s = sc.initial_state(1);
    apply(&mut s, &sc, &d(vec![StateOp::Move { to: "greenhouse".into() }])).unwrap();
    assert_eq!(s.location, "greenhouse");

    let bad_start = Scenario::from_yaml(&yaml.replace("start: hall", "start: lobby")).unwrap();
    assert!(bad_start.lints().iter().any(|l| matches!(l,
        crate::ScenarioError::UnknownStartLocation { start } if start == "lobby")));
    assert!(!lints.iter().any(|l| matches!(l, crate::ScenarioError::UnreachableLocation { .. })), "{lints:?}");
}

/// 【行けない場所 (2026-11-23、spec 38 Phase B の実測)】AI が組んだ 3 部屋の盤面に出口が
/// 1 つも無く、入口から先へ行けなかった (層 2 は指摘 0 件)。start と効果の move の行き先を
/// 根に出口をたどり、届かない場所を名指しする。gate は見ない (条件しだいの道も道)。
#[test]
fn locations_no_route_reaches_are_lints() {
    let yaml = r#"
title: t
start: entrance
allowed_flags: [落ちた, 鍵]
goal: { kind: always }
locations:
  entrance: { description: 入口, exits: [{ to: stair, gate: { kind: flag_is, key: 鍵, value: true } }] }
  stair: { description: 階段, exits: [{ to: entrance }] }
  pit: { description: 穴の底, exits: [{ to: cave }] }
  cave: { description: 洞窟, exits: [] }
  lamp_room: { description: 灯室, exits: [{ to: stair }] }
triggers:
  - id: fall
    when: { kind: flag_is, key: 落ちた, value: true }
    effects: [{ op: move, to: pit }]
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    let unreachable: Vec<String> = sc
        .lints()
        .into_iter()
        .filter_map(|l| match l {
            crate::ScenarioError::UnreachableLocation { location } => Some(location),
            _ => None,
        })
        .collect();
    // gate つきの道 (stair) も、効果の move の行き先 (pit) とその先 (cave) も行ける。
    // lamp_room は出口が外へ向いているだけで、どこからも入れない。
    assert_eq!(unreachable, vec!["lamp_room".to_string()]);
}

/// 【揮発 presence = 来訪者 (2026-07-25)】従来 override は**場所を持たなかった**ので、
/// 一度登場させるとモジュール中どこへ行っても付いてきた (「その瞬間だけ居させたい」が
/// 書けず、退場トリガーを別途書く運用負担になっていた)。`volatile: true` は適用時の
/// 現在地に紐づき、そこを離れた瞬間に破棄される → 実効 presence は `Location.present` の
/// **土台へ戻る**。永続 (同行者) との対比も同時に固定する。
#[test]
fn volatile_presence_expires_on_leaving_and_falls_back_to_location_set() {
    let yaml = r#"
title: t
start: tavern
allowed_flags: [使者到着]
goal: { kind: always }
characters:
  master: { name: 主人 }
  messenger: { name: 早馬の使者 }
  ally: { name: 相棒 }
locations:
  tavern: { description: 酒場, present: [master], exits: [{ to: road }] }
  road: { description: 街道, present: [], exits: [{ to: tavern }] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let mut s = sc.initial_state(1);
    assert_eq!(sc.present_at(&s), ["master".to_string()].into_iter().collect());

    // set_presence は authored 専権 (LLM 提案は却下) なので、トリガー効果と同じ
    // apply_ops 直行経路で入れる。
    let authored = |s: &mut GameState, ops: Vec<StateOp>| {
        apply_ops(
            s,
            &sc,
            &StateDelta::new("", ops),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
        );
    };

    // 来訪者 (揮発) と同行者 (永続) を同じ場所で登場させる。
    authored(
        &mut s,
        vec![
            StateOp::SetPresence {
                entity: "messenger".into(),
                present: true,
                volatile: true,
            },
            StateOp::SetPresence { entity: "ally".into(), present: true, volatile: false },
        ],
    );
    let here = sc.present_at(&s);
    assert!(here.contains("messenger") && here.contains("ally") && here.contains("master"));

    // 場所を離れる → 揮発だけ破棄。同行者は付いてくる。
    apply(&mut s, &sc, &d(vec![StateOp::Move { to: "road".into() }])).unwrap();
    assert!(
        !s.present_overrides.contains_key("messenger"),
        "揮発 override は Move で破棄される (state に残らない): {:?}",
        s.present_overrides
    );
    let road = sc.present_at(&s);
    assert!(!road.contains("messenger"), "来訪者は付いてこない: {road:?}");
    assert!(road.contains("ally"), "同行者は付いてくる (従来どおり): {road:?}");

    // 戻っても復活しない = 実効 presence は Location.present の土台へ戻っている。
    apply(&mut s, &sc, &d(vec![StateOp::Move { to: "tavern".into() }])).unwrap();
    let back = sc.present_at(&s);
    assert!(!back.contains("messenger"), "再訪で来訪者が蘇らない: {back:?}");
    assert!(back.contains("master"), "土台 (Location.present) はそのまま生きている: {back:?}");

    // 揮発の「不在」も同じ様式で書ける (この訪問の間だけ席を外している)。
    authored(
        &mut s,
        vec![StateOp::SetPresence { entity: "master".into(), present: false, volatile: true }],
    );
    assert!(!sc.present_at(&s).contains("master"), "揮発の退場も効く");
    apply(&mut s, &sc, &d(vec![StateOp::Move { to: "road".into() }])).unwrap();
    apply(&mut s, &sc, &d(vec![StateOp::Move { to: "tavern".into() }])).unwrap();
    assert!(sc.present_at(&s).contains("master"), "出直せば土台へ戻る");
}

/// 【旧セーブ互換】`present_overrides` の旧形式 (`entity: bool`) は untagged で
/// `Persistent` として読める (`LocationItem` / `StatInit` と同じ後方互換パターン)。
#[test]
fn old_saves_parse_bool_presence_overrides_as_persistent() {
    let s: GameState = serde_yaml::from_str(
        "location: hall\nrng: { seed: 1, cursor: 0 }\npresent_overrides: { alice: true, bob: false }\n",
    )
    .expect("旧形式が読める");
    assert_eq!(
        s.present_overrides.get("alice").map(|o| o.present()),
        Some(true)
    );
    assert!(s.present_overrides["alice"].at().is_none(), "旧形式は場所を持たない = 永続");
    assert_eq!(s.present_overrides.get("bob").map(|o| o.present()), Some(false));
}

/// 【キャラを別の場所へ行かせる = move_character (2026-09-23)】従来の上書きは
/// 同行者 (どこでも付いてくる) と来訪者 (立てた場所を離れたら消える) の 2 つで、
/// **キャラ本人の居場所**を持てなかった — 「仲間を先に酒場へ行かせ、酒場に着くとそこに居る」は
/// Location.present とフラグの組み合わせでしか書けなかった。配置は主人公が動いても残り、
/// その場所に居るときだけ居る。合流は set_presence で同行者に戻す。
#[test]
fn move_character_places_npc_elsewhere_and_survives_player_moves() {
    let yaml = r#"
title: t
start: square
goal: { kind: always }
characters:
  alice: { name: アリス }
locations:
  square: { description: 広場, present: [alice], exits: [{ to: road }] }
  road: { description: 街道, exits: [{ to: square }, { to: tavern }] }
  tavern: { description: 酒場, exits: [{ to: road }] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let mut s = sc.initial_state(1);
    let authored = |s: &mut GameState, ops: Vec<StateOp>| {
        apply_ops(
            s,
            &sc,
            &StateDelta::new("", ops),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
        );
    };
    let mv = |s: &mut GameState, to: &str| {
        apply(s, &sc, &d(vec![StateOp::Move { to: to.into() }])).unwrap();
    };

    // 先に酒場へ行かせる → 広場 (土台に名前がある) からも消える。
    authored(&mut s, vec![StateOp::MoveCharacter { entity: "alice".into(), to: "tavern".into() }]);
    assert!(!sc.present_at(&s).contains("alice"), "行かせた後は元の場所に居ない");

    // 主人公が動いても配置は破棄されない (来訪者との差)。道中には居ない。
    mv(&mut s, "road");
    assert!(!sc.present_at(&s).contains("alice"), "付いてこない");
    assert!(s.present_overrides.contains_key("alice"), "主人公の move で配置が消えない");
    mv(&mut s, "tavern");
    assert!(sc.present_at(&s).contains("alice"), "酒場に着くとそこに居る");

    // 合流 = 同行者へ戻す → 以後は付いてくる。
    authored(&mut s, vec![StateOp::SetPresence { entity: "alice".into(), present: true, volatile: false }]);
    mv(&mut s, "road");
    assert!(sc.present_at(&s).contains("alice"), "合流後は同行する");

    // LLM 提案は set_presence と同じく却下 (キャラの居場所の捏造遮断)。
    let v = adjudicate(
        &s,
        &sc,
        &d(vec![StateOp::MoveCharacter { entity: "alice".into(), to: "tavern".into() }]),
    );
    match v {
        Verdict::Reject { reasons: rs } => assert!(
            rs.iter().any(|r| matches!(r, RejectReason::PresenceSetNotAllowed { entity } if entity == "alice")),
            "PresenceSetNotAllowed で却下: {rs:?}"
        ),
        other => panic!("却下されるべき: {other:?}"),
    }
    assert!(crate::AUTHORED_ONLY_OPS.contains(&"move_character"), "schema からも除外される");

    // セーブの往復: 配置は {at} だけの形で、来訪者 {present, at} と取り違えない。
    authored(&mut s, vec![StateOp::MoveCharacter { entity: "alice".into(), to: "tavern".into() }]);
    let back: GameState = serde_yaml::from_str(&serde_yaml::to_string(&s).unwrap()).unwrap();
    assert_eq!(back.present_overrides["alice"], crate::state::PresenceOverride::Placed { at: "tavern".into() });

    // 章をまたぐと配置は捨てる (場所の id はモジュール内でしか意味を持たない)。
    let next = sc.transition(&s, &sc);
    assert!(!next.present_overrides.contains_key("alice"), "transition で配置は持ち越さない");
}

/// move_character の死んだ参照 (幻の行き先・NPC でない entity) は lint で名指しする。
/// どちらもエラーも出ず「二度と会えない / 何も起きない」になるので、沈黙させない。
#[test]
fn move_character_dead_references_are_linted() {
    let yaml = r#"
title: t
start: square
allowed_flags: [f]
goal: { kind: always }
characters:
  alice: { name: アリス }
triggers:
  - id: send
    when: { kind: flag_is, key: f, value: true }
    effects:
      - { op: move_character, entity: alice, to: tavernX }
      - { op: move_character, entity: player, to: tavern }
      - { op: move_character, entity: alice, to: tavern }
locations:
  square: { description: d, exits: [{ to: tavern }] }
  tavern: { description: d }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "lint は load を拒否しない: {:?}", sc.validate());
    let lints = sc.lints();
    assert!(lints.iter().any(|l| matches!(l,
        crate::ScenarioError::UnknownLocationInMoveCharacter { origin, entity, to }
            if to == "tavernX" && entity == "alice" && origin.contains("send"))), "{lints:?}");
    assert!(lints.iter().any(|l| matches!(l,
        crate::ScenarioError::MoveCharacterNotACharacter { entity, .. } if entity == "player")), "{lints:?}");
    assert_eq!(lints.len(), 2, "正しい行き先・NPC には出ない = 偽陽性なし: {lints:?}");
}

/// 【登場/退場 (spec 04)】authored トリガーの set_presence で entity が登場/退場し、
/// `present_at` が場所ベース ± override を反映する。
#[test]
fn presence_override_via_trigger_changes_present_at() {
    let yaml = r#"
title: t
start: hall
allowed_flags: [scene2]
goal: { kind: flag_is, key: scene2, value: true }
characters:
  alice: { name: アリス }
  bob: { name: ボブ }
locations:
  hall: { description: d, present: [alice], exits: [] }
triggers:
  - id: swap_cast
    when: { kind: always }
    effects:
      - { op: set_presence, entity: bob, present: true }
      - { op: set_presence, entity: alice, present: false }
      - { op: set_flag, key: scene2, value: true }
    narration: ボブが入り、アリスが去る。
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let mut s = sc.initial_state(1);
    // 初期: hall は present:[alice] → 実効 presence は {alice}。
    assert!(sc.present_at(&s).contains("alice"));
    assert!(!sc.present_at(&s).contains("bob"));
    // 空デルタ → always トリガー発火 → bob 登場・alice 退場。
    apply(&mut s, &sc, &d(vec![])).expect("空デルタは合法");
    let present = sc.present_at(&s);
    assert!(present.contains("bob"), "bob が登場 (override true)");
    assert!(!present.contains("alice"), "alice が退場 (override false が場所ベースを上書き)");
}

/// 【捏造遮断 (spec 04)】LLM が set_presence でキャラを勝手に登場させようとしても却下される
/// (GrantSkill/SetAttribute/RecordTurn と同型の authored 専権)。
#[test]
fn llm_proposed_set_presence_is_rejected() {
    let sc = Scenario::from_yaml(concat!(
        "title: t\nstart: hall\n",
        "characters: { alice: { name: アリス } }\n",
        "goal: { kind: always }\n",
        "locations:\n  hall: { description: d, items: {}, exits: [] }\n"
    ))
    .unwrap();
    let s = sc.initial_state(1);
    let delta = d(vec![StateOp::SetPresence { entity: "alice".into(), present: true, volatile: false }]);
    match adjudicate(&s, &sc, &delta) {
        Verdict::Reject { reasons } => assert!(
            reasons
                .iter()
                .any(|r| matches!(r, RejectReason::PresenceSetNotAllowed { entity } if entity == "alice")),
            "PresenceSetNotAllowed で却下されるべき"
        ),
        Verdict::Accept => panic!("LLM の set_presence は却下されるべき (キャラ勝手登場の捏造)"),
    }
}

/// 【持ち越し (spec 04)】登場/退場のオーバーライドが次モジュールへ持ち越される (仲間が同行する)。
#[test]
fn transition_carries_present_overrides() {
    let a = Scenario::from_yaml(concat!(
        "title: A\nstart: hall\n",
        "characters: { bob: { name: ボブ } }\n",
        "goal: { kind: always }\n",
        "locations:\n  hall: { description: d, exits: [] }\n"
    ))
    .unwrap();
    let b = Scenario::from_yaml(concat!(
        "title: B\nstart: road\n",
        "characters: { bob: { name: ボブ } }\n",
        "goal: { kind: always }\n",
        "locations:\n  road: { description: d, exits: [] }\n"
    ))
    .unwrap();
    let mut s = a.initial_state(1);
    s.present_overrides.insert("bob".into(), crate::state::PresenceOverride::Persistent(true));
    s.present_overrides.insert("alice".into(), crate::state::PresenceOverride::Persistent(false));
    let next = b.transition(&s, &a);
    assert_eq!(next.present_overrides.get("bob").map(|o| o.present()), Some(true), "登場が次モジュールへ持ち越し");
    assert_eq!(next.present_overrides.get("alice").map(|o| o.present()), Some(false), "退場も持ち越し");
    // B は bob を cast に持つので、持ち越した仲間が次の画面でも同行する。
    assert!(b.present_at(&next).contains("bob"), "持ち越した登場が次の画面の presence に出る");
}

/// 【純粋性】adjudicate は trigger を発火させない (state を一切変えない)。
/// 発火は受理・適用後の apply の責務であり、裁定は純粋なまま。
#[test]
fn adjudicate_does_not_fire_triggers() {
    let sc = recall();
    let s = sc.initial_state(7);
    let v = adjudicate(&s, &sc, &raise_affection(30));
    assert!(v.is_accept(), "好感度上昇自体は受理される");
    assert!(!s.flag("promise_remembered"), "adjudicate は発火させない (純粋)");
    assert!(s.fired.is_empty(), "adjudicate は fired を変えない");
}


/// 【着くと居る人物 (spec 39)】移動を語るターンの GM に見せる「行き先の顔ぶれ」は、写しへ move を当てた
/// **本物の適用**で決まる。静的な `present` だけでなく、到着時のトリガーでの同行 (station の Sayo の型)・
/// 来訪者の破棄・配置 (`move_character`) も同じ経路で通る。通れない出口は None。算出しても正本は動かない。
#[test]
fn present_on_arrival_runs_the_real_move_on_a_copy() {
    let yaml = r#"
title: t
start: square
allowed_flags: [met, vault_open]
goal: { kind: always }
characters:
  guide: { name: 案内人 }
  owner: { name: 店主 }
  visitor: { name: 客 }
  scout: { name: 斥候 }
locations:
  square:
    description: 広場
    present: [guide]
    exits: [{ to: shop }, { to: lab }, { to: vault, gate: { kind: flag_is, key: vault_open, value: true } }]
  shop: { description: 店, present: [owner], exits: [{ to: square }] }
  lab: { description: 研究室, exits: [{ to: square }] }
  vault: { description: 金庫, exits: [] }
triggers:
  - id: guide_follows_to_shop
    when: { kind: all, of: [{ kind: flag_is, key: met, value: true }, { kind: location_is, at: shop }] }
    effects: [ { op: set_presence, entity: guide, present: true, volatile: true } ]
    repeatable: true
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert_eq!(sc.validate(), Vec::new(), "{:?}", sc.validate());
    let mut s = sc.initial_state(7);
    let names = |v: Option<BTreeSet<String>>| v.map(|set| set.into_iter().collect::<Vec<_>>());

    // 静的な present: 店には店主。研究室は誰もいない (案内人は広場の土台にしか居ない)。
    assert_eq!(names(present_on_arrival(&s, &sc, "shop")), Some(vec!["owner".to_string()]));
    assert_eq!(names(present_on_arrival(&s, &sc, "lab")), Some(vec![]));
    // 通れない出口 (gate 未達) と、出口の無い行き先は None。
    assert_eq!(present_on_arrival(&s, &sc, "vault"), None);
    assert_eq!(present_on_arrival(&s, &sc, "nowhere"), None);

    // 到着時のトリガーでの同行: 出会った後は、店へ行くと案内人も居る (GM が「残してきた」と書いた型)。
    s.flags.insert("met".into(), true);
    assert_eq!(
        names(present_on_arrival(&s, &sc, "shop")),
        Some(vec!["guide".to_string(), "owner".to_string()])
    );
    assert_eq!(names(present_on_arrival(&s, &sc, "lab")), Some(vec![]), "トリガーの無い行き先には来ない");

    // 来訪者 (揮発) は広場を離れると消える / 配置した斥候は配置先にだけ居る。
    s.present_overrides.insert(
        "visitor".into(),
        crate::state::PresenceOverride::Volatile { present: true, at: "square".into() },
    );
    s.present_overrides.insert("scout".into(), crate::state::PresenceOverride::Placed { at: "lab".into() });
    assert!(sc.present_at(&s).contains("visitor"), "いまは広場に客が居る");
    assert_eq!(names(present_on_arrival(&s, &sc, "lab")), Some(vec!["scout".to_string()]));
    assert!(!present_on_arrival(&s, &sc, "shop").unwrap().contains("visitor"), "来訪者は移動で消える");
    assert!(!present_on_arrival(&s, &sc, "shop").unwrap().contains("scout"), "配置は配置先にだけ居る");

    // 算出は写しで閉じる: 正本・RNG・発火済み・ターンは動かない。
    let before = s.clone();
    for to in ["shop", "lab", "vault"] {
        let _ = present_on_arrival(&s, &sc, to);
    }
    assert_eq!(s, before, "算出しても正本は無傷");
}
