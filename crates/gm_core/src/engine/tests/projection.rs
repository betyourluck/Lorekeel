//! 逐次射影 (spec 09) と Gate の未充足理由。

use super::*;

/// spec 09 PoC 用の小盤面: 砂浜で建材を拾い、シェルターを組む (mujinto T15/T16 の再現形)。
const PROJECTION_BOARD: &str = r#"
title: t
start: beach
allowed_flags: [made_shelter, blessed, after_blessed]
flag_rules:
  after_blessed: { kind: flag_is, key: blessed, value: true }
locations:
  beach:
    description: d
    items:
      流木: { when: { kind: always }, take: infinite }
      小石: { when: { kind: always }, take: infinite }
    exits: []
challenges:
  build_shelter:
    description: 流木と小石でシェルターを組む
    requires:
      kind: all
      of:
        - { kind: location_is, at: beach }
        - { kind: has_item, entity: player, item: 流木 }
        - { kind: has_item, entity: player, item: 小石 }
    sides: 1
    dc: 1
    on_success: { flag: made_shelter }
  bless:
    description: 祝福の儀 (成功で blessed)
    sides: 1
    dc: 1
    on_success: { flag: blessed }
goal: { kind: flag_is, key: made_shelter, value: true }
"#;

/// 【逐次射影裁定 (spec 09-A)】「拾って組む」を 1 delta に束ねられる — adjudicate は
/// op を書かれた順に検証し、受理した決定論 op を射影に仮適用してから次を検証する
/// (裁定 = apply のドライラン)。旧来はターン開始時点の一括評価で ChallengeLocked に
/// なっていた (mujinto T15 の catch-22)。
#[test]
fn sequential_projection_allows_pick_then_use_in_one_delta() {
    let sc = Scenario::from_yaml(PROJECTION_BOARD).unwrap();
    let mut s = sc.initial_state(1);
    let delta = d(vec![
        StateOp::AddItem { item: "流木".into() },
        StateOp::AddItem { item: "小石".into() },
        StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "build_shelter".into() },
    ]);
    assert!(
        matches!(adjudicate(&s, &sc, &delta), Verdict::Accept),
        "拾ってから組む束は受理される: {:?}",
        adjudicate(&s, &sc, &delta)
    );
    apply(&mut s, &sc, &delta).expect("適用できる");
    assert!(s.flag("made_shelter"), "sides:1 dc:1 なので必ず成功しシェルターが立つ");
}

/// 【順序の意味 (spec 09-A)】ops は書かれた順に裁く — 「組んでから拾う」順は
/// attempt の時点で未所持なので従来どおり却下される (順序は作者/LLM の責任)。
#[test]
fn order_matters_use_before_pick_is_rejected() {
    let sc = Scenario::from_yaml(PROJECTION_BOARD).unwrap();
    let s = sc.initial_state(1);
    let delta = d(vec![
        StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "build_shelter".into() },
        StateOp::AddItem { item: "流木".into() },
        StateOp::AddItem { item: "小石".into() },
    ]);
    match adjudicate(&s, &sc, &delta) {
        Verdict::Reject { reasons } => assert!(
            reasons.iter().any(|r| matches!(r, RejectReason::ChallengeLocked { .. })),
            "{reasons:?}"
        ),
        Verdict::Accept => panic!("attempt 時点で未所持なので却下されるべき"),
    }
}

/// 【自壊する束の名指し (2026-09-03, 実プレイ #95)】前提 gate が**ターン開始時には真**なのに
/// 同じ delta の先行 op が射影の中でそれを壊すと、従来の却下理由は「必要: 流木を所持」としか
/// 言わず、画面では持っているので LLM は同じ形を繰り返して max_attempts を使い切った
/// (eat_fish に `remove_item 焼き魚` を先置き = challenge の帰結を自分で二重に書く)。
/// 理由は**壊した op を名指し**し、消すか順序を入れ替えれば通ると語る (#42 の規律)。
/// 最初から未達なら名指ししない (本当に未達 = 従来どおり)。
#[test]
fn self_broken_premise_names_the_earlier_op() {
    let sc = Scenario::from_yaml(PROJECTION_BOARD).unwrap();
    let mut s = sc.initial_state(1);
    s.add_to_inventory(PLAYER, "流木");
    s.add_to_inventory(PLAYER, "小石");
    // 自壊: 流木を手放してから流木の要る挑戦
    let delta = d(vec![
        StateOp::RemoveItem { item: "流木".into() },
        StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "build_shelter".into() },
    ]);
    let reasons = match adjudicate(&s, &sc, &delta) {
        Verdict::Reject { reasons } => reasons,
        Verdict::Accept => panic!("射影で流木が消えるので却下されるべき"),
    };
    let locked = reasons
        .iter()
        .find(|r| matches!(r, RejectReason::ChallengeLocked { .. }))
        .expect("ChallengeLocked が出る");
    match locked {
        RejectReason::ChallengeLocked { broken_by, .. } => assert_eq!(
            broken_by,
            &Some(StateOp::RemoveItem { item: "流木".into() }),
            "壊した op が構造化データで載る"
        ),
        _ => unreachable!(),
    }
    let ja = locked.localize(crate::Lang::Ja);
    assert!(
        ja.contains("remove_item") && ja.contains("流木") && ja.contains("開始時"),
        "文面が先行 op を名指しし、開始時には満たされていたと語る: {ja}"
    );
    let en = locked.localize(crate::Lang::En);
    assert!(en.contains("remove_item") && en.contains("流木"), "{en}");

    // 対照 1: 最初から未達 (何も持っていない) は名指ししない = 本当に未達。
    let fresh = sc.initial_state(1);
    match adjudicate(&fresh, &sc, &delta) {
        Verdict::Reject { reasons } => {
            let r = reasons.iter().find(|r| matches!(r, RejectReason::ChallengeLocked { .. })).unwrap();
            assert!(matches!(r, RejectReason::ChallengeLocked { broken_by: None, .. }), "{r:?}");
            assert!(!r.localize(crate::Lang::Ja).contains("開始時"), "{}", r.localize(crate::Lang::Ja));
        }
        Verdict::Accept => panic!("未所持なので却下"),
    }

    // 対照 2: 順序を入れ替えれば (挑戦 → 手放す) 受理される = 文面の助言どおり通る。
    let swapped = d(vec![
        StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "build_shelter".into() },
        StateOp::RemoveItem { item: "流木".into() },
    ]);
    assert!(matches!(adjudicate(&s, &sc, &swapped), Verdict::Accept), "{:?}", adjudicate(&s, &sc, &swapped));

    // 移動の gate でも同じ (MoveGateUnmet): 鍵を手放してから鍵の要る出口。
    let board = r#"
title: t
start: a
allowed_flags: []
locations:
  a:
    description: d
    items:
      key: { when: { kind: always }, take: infinite }
    exits:
      - { to: b, gate: { kind: has_item, entity: player, item: key } }
  b:
    description: d
    exits: []
goal: { kind: always }
"#;
    let sc2 = Scenario::from_yaml(board).unwrap();
    let mut s2 = sc2.initial_state(1);
    s2.add_to_inventory(PLAYER, "key");
    let delta2 = d(vec![StateOp::RemoveItem { item: "key".into() }, StateOp::Move { to: "b".into() }]);
    match adjudicate(&s2, &sc2, &delta2) {
        Verdict::Reject { reasons } => {
            let r = reasons.iter().find(|r| matches!(r, RejectReason::MoveGateUnmet { .. })).unwrap();
            assert!(
                matches!(r, RejectReason::MoveGateUnmet { broken_by: Some(StateOp::RemoveItem { .. }), .. }),
                "{r:?}"
            );
            assert!(r.localize(crate::Lang::Ja).contains("remove_item"), "{}", r.localize(crate::Lang::Ja));
        }
        Verdict::Accept => panic!("鍵を手放した後なので却下"),
    }
}

/// 【重複拾得の no-op (spec 09-B)】既に所持している物への add_item は却下でなく
/// 受理して no-op (mujinto T16: 「念のため再拾得」を束ねた delta が ItemAlreadyHeld で
/// 全体却下されていた)。inventory は集合なので複製は構造的に起きず、複製穴の守りは
/// taken_items (take:once の再取得却下) が担い続ける。
#[test]
fn duplicate_add_item_is_noop_when_already_held() {
    let sc = Scenario::from_yaml(PROJECTION_BOARD).unwrap();
    let mut s = sc.initial_state(1);
    apply(&mut s, &sc, &d(vec![
        StateOp::AddItem { item: "流木".into() },
        StateOp::AddItem { item: "小石".into() },
    ]))
    .unwrap();

    // 所持済みのまま「念のため拾い直して組む」— T16 の形がそのまま通る。
    let delta = d(vec![
        StateOp::AddItem { item: "流木".into() },
        StateOp::AddItem { item: "小石".into() },
        StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "build_shelter".into() },
    ]);
    assert!(matches!(adjudicate(&s, &sc, &delta), Verdict::Accept));
    apply(&mut s, &sc, &delta).unwrap();
    assert!(s.flag("made_shelter"));
    assert_eq!(
        s.inventory.get(PLAYER).map(|i| i.len()),
        Some(2),
        "no-op なので複製は生まれない"
    );
}

/// 【ダイス帰結は射影しない (spec 09-A)】判定の成否は apply 時に出目で確定する —
/// 純粋な adjudicate は帰結 (on_success フラグ) を先取りできないので、判定結果に
/// 依存する後続 op は同一 delta に束ねられない (次ターンで動く。物語的にも正しい制約)。
#[test]
fn dice_outcomes_are_not_projected() {
    let sc = Scenario::from_yaml(PROJECTION_BOARD).unwrap();
    let s = sc.initial_state(1);
    // bless は sides:1 dc:1 で必ず成功するが、裁定はそれを知ってはならない。
    let delta = d(vec![
        StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "bless".into() },
        StateOp::SetFlag { key: "after_blessed".into(), value: true },
    ]);
    match adjudicate(&s, &sc, &delta) {
        Verdict::Reject { reasons } => assert!(
            reasons.iter().any(|r| matches!(r, RejectReason::FlagGateUnmet { key, .. } if key == "after_blessed")),
            "{reasons:?}"
        ),
        Verdict::Accept => panic!("判定帰結 (blessed) は射影されないので却下されるべき"),
    }
}

/// 【却下理由の actionable 化 (#42)】gate 未達系の却下 (move/flag/item/challenge) は
/// **満たすべき条件そのもの**を理由に載せる。「移動条件が未達」だけでは LLM が
/// 「move は失敗する」としか学べず、以後 move を出さなくなり語りだけで移動した気になる
/// (回避学習)。条件を明示すれば「条件を満たす計画」へ転じる (#31 の UnknownStat entity /
/// FlagNotAllowed available と同じ診断可能性の一般化)。
#[test]
fn gate_unmet_reasons_carry_requirement() {
    let yaml = r#"
title: t
start: cell
allowed_flags: [drawer_opened, door_unlocked]
flag_rules:
  door_unlocked: { kind: has_item, item: rusty_key }
locations:
  cell:
    description: d
    items:
      rusty_key: { kind: flag_is, key: drawer_opened, value: true }
    exits:
      - { to: corridor, gate: { kind: flag_is, key: door_unlocked, value: true } }
  corridor: { description: d, items: {}, exits: [] }
goal: { kind: location_is, at: corridor }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let s = sc.initial_state(1);

    // move: 未達の gate (door_unlocked) が理由文に現れる。
    let d1 = d(vec![StateOp::Move { to: "corridor".into() }]);
    match adjudicate(&s, &sc, &d1) {
        Verdict::Reject { reasons } => {
            let text = reasons[0].localize(crate::Lang::Ja);
            assert!(text.contains("door_unlocked"), "必要条件を明示する: {text}");
        }
        _ => panic!("却下されるはず"),
    }
    // set_flag: flag_rules の gate (rusty_key 所持) が理由文に現れる。
    let d2 = d(vec![StateOp::SetFlag { key: "door_unlocked".into(), value: true }]);
    match adjudicate(&s, &sc, &d2) {
        Verdict::Reject { reasons } => {
            let text = reasons[0].localize(crate::Lang::Ja);
            assert!(text.contains("rusty_key"), "必要条件を明示する: {text}");
        }
        _ => panic!("却下されるはず"),
    }
    // add_item: 場所アイテムの取得条件 (drawer_opened) が理由文に現れる。
    let d3 = d(vec![StateOp::AddItem { item: "rusty_key".into() }]);
    match adjudicate(&s, &sc, &d3) {
        Verdict::Reject { reasons } => {
            let text = reasons[0].localize(crate::Lang::Ja);
            assert!(text.contains("drawer_opened"), "必要条件を明示する: {text}");
        }
        _ => panic!("却下されるはず"),
    }
}

/// 【どの条件が false かの名指し (2026-07-09, mujinto 実プレイ発見)】`All` gate が
/// 却下されたとき、`unmet` は**現に false の葉条件だけ**を運ぶ — 4 条件のうち 1 つが
/// 未達でも「どれがダメか」が正本から読めるので、作者は「フラグを満たしているのに
/// 却下される」がバグか本当に未達かを切り分けられる。localize も未達葉を名指しする。
#[test]
fn gate_unmet_names_the_failing_leaf_in_an_all_gate() {
    // requires: beach にいる / 手製の弓 所持 / beast_defeated==true / dangerous==false。
    // 初期状態は beach・弓所持・dangerous=false は満たし、beast_defeated だけ false。
    let yaml = r#"
title: t
start: beach
allowed_flags: [beast_defeated, dangerous_beast_defeated]
initial_inventory: [手製の弓]
locations:
  beach: { description: d, items: {}, exits: [] }
challenges:
  hunt:
    description: 危険な獣を狩る
    sides: 20
    dc: 15
    requires:
      kind: all
      of:
        - { kind: location_is, at: beach }
        - { kind: has_item, item: 手製の弓 }
        - { kind: flag_is, key: beast_defeated, value: true }
        - { kind: flag_is, key: dangerous_beast_defeated, value: false }
goal: { kind: flag_is, key: dangerous_beast_defeated, value: true }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let s = sc.initial_state(1);
    let delta = d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(),
        challenge: "hunt".into(),
    }]);
    match adjudicate(&s, &sc, &delta) {
        Verdict::Reject { reasons } => {
            let unmet = reasons
                .iter()
                .find_map(|r| match r {
                    RejectReason::ChallengeLocked { unmet, .. } => Some(unmet),
                    _ => None,
                })
                .expect("ChallengeLocked が出る");
            // 満たしている 3 条件はノイズなので出さず、未達の 1 葉だけを名指す。
            assert_eq!(
                unmet,
                &vec![crate::Gate::FlagIs { key: "beast_defeated".into(), value: true }],
                "未達は beast_defeated だけ (他 3 条件は満たしている): {unmet:?}"
            );
            // localize も未達葉を名指しし、満たしている条件を犯人扱いしない。
            let text = reasons[0].localize(crate::Lang::Ja);
            assert!(text.contains("未達"), "文面が未達を名指す: {text}");
            assert!(text.contains("beast_defeated"), "犯人フラグ名が出る: {text}");
        }
        _ => panic!("beast_defeated 未達で却下されるはず"),
    }
}
