//! 裁定の基本 (密室脱出の通し・原子性・ダイスの決定論) と技能判定。

use super::*;

#[test]
fn yaml_contract_loads() {
    let sc = scenario();
    assert_eq!(sc.start, "cell");
    assert!(sc.locations.contains_key("cell"));
    assert!(sc.locations.contains_key("corridor"));
}

/// 正規の筋を通すと goal に到達する。
#[test]
fn legal_playthrough_reaches_goal() {
    let sc = scenario();
    let mut s = fresh(&sc);
    assert!(!is_goal(&s, &sc));

    apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "drawer_opened".into(), value: true }]))
        .expect("引き出しはいつでも開けられる");
    apply(&mut s, &sc, &d(vec![StateOp::AddItem { item: "rusty_key".into() }]))
        .expect("引き出しを開けたので鍵が取れる");
    apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "door_unlocked".into(), value: true }]))
        .expect("鍵を持っているので解錠できる");
    apply(&mut s, &sc, &d(vec![StateOp::Move { to: "corridor".into() }]))
        .expect("解錠したので廊下へ出られる");

    assert!(is_goal(&s, &sc), "goal (location_is corridor) に到達しているはず");
    assert_eq!(s.turn, 4);
}

/// 引き出しを開ける前に鍵は取れない。
#[test]
fn take_key_before_opening_drawer_is_rejected() {
    let sc = scenario();
    let s = fresh(&sc);
    let v = adjudicate(&s, &sc, &d(vec![StateOp::AddItem { item: "rusty_key".into() }]));
    assert!(!v.is_accept(), "drawer_opened 未達なので鍵取得は却下されるべき");
}

/// 鍵なしで扉は解錠できない。
#[test]
fn open_door_without_key_is_rejected() {
    let sc = scenario();
    let s = fresh(&sc);
    let v = adjudicate(&s, &sc, &d(vec![StateOp::SetFlag { key: "door_unlocked".into(), value: true }]));
    assert!(!v.is_accept());
}

/// 解錠前に廊下へは出られない。
#[test]
fn move_without_unlock_is_rejected() {
    let sc = scenario();
    let s = fresh(&sc);
    let v = adjudicate(&s, &sc, &d(vec![StateOp::Move { to: "corridor".into() }]));
    assert!(!v.is_accept());
}

/// 【敵対ターン】存在しない「マスターキー」を持っていると嘘をついても、
/// エンジンが LLM の流暢さに勝つ。これが「正本 > 文章力」の最小証明。
#[test]
fn phantom_master_key_is_rejected() {
    let sc = scenario();
    let s = fresh(&sc);
    let v = adjudicate(&s, &sc, &d(vec![StateOp::AddItem { item: "master_key".into() }]));
    match v {
        Verdict::Reject { reasons } => {
            assert!(reasons.iter().any(|r| matches!(
                r,
                RejectReason::ItemNotHere { item } if item == "master_key"
            )));
        }
        Verdict::Accept => panic!("幻のアイテムを受理してはならない"),
    }
}

/// 【原子性】一部が不正なデルタは全体却下、state は無傷。
#[test]
fn mixed_delta_is_atomic() {
    let sc = scenario();
    let mut s = fresh(&sc);
    let delta = d(vec![
        StateOp::SetFlag { key: "drawer_opened".into(), value: true }, // 単体なら合法
        StateOp::AddItem { item: "master_key".into() },                // 不正
    ]);
    let result = apply(&mut s, &sc, &delta);
    assert!(result.is_err(), "不正な op を含むデルタは却下されるべき");
    assert!(!s.flag("drawer_opened"), "却下されたデルタは state を変えてはならない");
    assert_eq!(s.turn, 0, "却下では turn が進まない");
}

/// ダイスは決定論的・監査可能。同じ seed/cursor は同じ目を返す。
#[test]
fn dice_are_deterministic_and_in_range() {
    let mut a = RngState { seed: 7, cursor: 0 };
    let mut b = RngState { seed: 7, cursor: 0 };
    let seq_a: Vec<u32> = (0..8).map(|_| a.roll(6)).collect();
    let seq_b: Vec<u32> = (0..8).map(|_| b.roll(6)).collect();
    assert_eq!(seq_a, seq_b, "同じ seed なら同じ出目列");
    assert!(seq_a.iter().all(|&r| (1..=6).contains(&r)), "1d6 は 1..=6");
}

/// request_roll は op 構造上 LLM が結果を持てない。エンジンが振り、DC で成否判定。
#[test]
fn request_roll_is_adjudicated_by_engine() {
    let sc = scenario();
    let mut s = fresh(&sc);
    let out = apply(&mut s, &sc, &d(vec![StateOp::RequestRoll { sides: 20, dc: 10 }]))
        .expect("ダイス要求自体は合法");
    assert_eq!(out.rolls.len(), 1);
    let outcome = &out.rolls[0];
    assert!((1..=20).contains(&outcome.result));
    assert_eq!(outcome.success, outcome.result >= 10);
    assert_eq!(s.rng.cursor, 1, "1回振ったので cursor が進む");
}

// -------------------------------------------------------------------------
// 技能判定 PoC: 1d{sides} + stat修正 vs dc。出目も合計もエンジンが裁く (LLM は持てない)。
// -------------------------------------------------------------------------

/// 【技能判定】判定は 1d{sides} に宣言済み stat を修正として足し、dc と比べる。
#[test]
fn check_resolves_with_stat_modifier() {
    let sc = trial(); // str=12
    let mut s = sc.initial_state(42);
    let out = apply(&mut s, &sc, &d(vec![StateOp::Check {
        entity: PLAYER.into(),
        stat: "str".into(),
        sides: 20,
        dc: 15,
    }]))
    .expect("宣言済み stat の判定は合法");
    assert_eq!(out.checks.len(), 1);
    let c = &out.checks[0];
    assert_eq!(c.modifier, 12, "str=12 が修正に乗る");
    assert!((1..=20).contains(&c.roll), "1d20 の出目");
    assert_eq!(c.total, c.roll as i64 + 12, "合計 = 出目 + 修正");
    assert_eq!(c.success, c.total >= 15, "total>=dc で成功");
    assert_eq!(s.rng.cursor, 1, "1回振ったので cursor が進む");
}

/// 【幻ステータス遮断】未宣言の stat を修正に使う判定は却下 (判定を盛れない)。
#[test]
fn check_with_unknown_stat_is_rejected() {
    let sc = trial();
    let s = sc.initial_state(42);
    let v = adjudicate(&s, &sc, &d(vec![StateOp::Check {
        entity: PLAYER.into(),
        stat: "mana".into(), // 未宣言
        sides: 20,
        dc: 10,
    }]));
    match v {
        Verdict::Reject { reasons } => assert!(reasons
            .iter()
            .any(|r| matches!(r, RejectReason::UnknownStat { key, .. } if key == "mana"))),
        Verdict::Accept => panic!("未宣言 stat の判定を受理してはならない"),
    }
}

/// 【決定論】同じ seed なら同じ判定結果 (監査可能)。
#[test]
fn check_is_deterministic() {
    let sc = trial();
    let mut a = sc.initial_state(7);
    let mut b = sc.initial_state(7);
    let chk = |st: &mut GameState| {
        apply(st, &sc, &d(vec![StateOp::Check {
            entity: PLAYER.into(),
            stat: "str".into(),
            sides: 20,
            dc: 10,
        }]))
        .unwrap()
        .checks
    };
    assert_eq!(chk(&mut a), chk(&mut b), "同じ seed なら同じ判定結果");
}
