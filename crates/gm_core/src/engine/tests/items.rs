//! NPC の所持品と譲渡 (give_item)。

use super::*;

// -------------------------------------------------------------------------
// NPC inventory + 譲渡 PoC: 持っていない物は渡せない (#23 の engine 側バックストップ)。
// 所持物は閉世界・キャラ別。player は拾い、NPC は譲渡でのみ受け取る。
// -------------------------------------------------------------------------

/// 【正規の譲渡】花を摘んでアリスに渡すと、アリスの所持物に移り goal 到達。
#[test]
fn give_transfers_held_item() {
    let sc = gift();
    let mut s = sc.initial_state(7);
    apply(&mut s, &sc, &d(vec![StateOp::AddItem { item: "flower".into() }]))
        .expect("花は摘める");
    assert!(s.has_item(PLAYER, "flower"));
    apply(&mut s, &sc, &d(vec![StateOp::GiveItem {
        from: PLAYER.into(),
        to: "alice".into(),
        item: "flower".into(),
    }]))
    .expect("所持している花は渡せる");
    assert!(s.has_item("alice", "flower"), "アリスの所持物に移る");
    assert!(!s.has_item(PLAYER, "flower"), "player の手からは離れる");
    assert!(is_goal(&s, &sc), "goal (alice が flower を所持) 到達");
}

/// 【行商ネックレス遮断】所持していない物は渡せない (engine バックストップ)。
#[test]
fn cannot_give_unheld_item() {
    let sc = gift();
    let mut s = sc.initial_state(7);
    // 摘む前に渡そうとする。
    let delta = d(vec![StateOp::GiveItem {
        from: PLAYER.into(),
        to: "alice".into(),
        item: "flower".into(),
    }]);
    match adjudicate(&s, &sc, &delta) {
        Verdict::Reject { reasons } => assert!(reasons
            .iter()
            .any(|r| matches!(r, RejectReason::ItemNotHeld { item, .. } if item == "flower"))),
        Verdict::Accept => panic!("持っていない物の譲渡を受理してはならない"),
    }
    assert!(apply(&mut s, &sc, &delta).is_err());
    assert!(!s.has_item("alice", "flower"), "却下なら誰の手にも渡らない");
}

/// 【#95 の隣 (2026-09-07)】NPC が持つ物を主人公が `remove_item` で使おうとすると
/// `ItemNotHeld` になるが、旧文面は「所持していないので手放せない」だけで**誰が持っているか**
/// を言わず、LLM には画面 (所持品: alice: flower) と矛盾して見えた。理由が `held_by` を運び、
/// 文面が「give_item で戻してから remove_item」を名指す (#42 の規律)。戻す手を先に並べれば
/// 同じターンで受理される (spec 09 の逐次射影)。
#[test]
fn remove_item_held_by_npc_names_the_holder_and_the_fix() {
    let sc = gift();
    let mut s = sc.initial_state(1);
    apply(&mut s, &sc, &d(vec![StateOp::AddItem { item: "flower".into() }])).unwrap();
    apply(&mut s, &sc, &d(vec![StateOp::GiveItem {
        from: "player".into(),
        to: "alice".into(),
        item: "flower".into(),
    }]))
    .unwrap();
    assert!(s.has_item("alice", "flower"));

    // NPC の手にある物へ直接 remove_item → 却下、理由は持ち主を名指す。
    let bad = d(vec![StateOp::RemoveItem { item: "flower".into() }]);
    match adjudicate(&s, &sc, &bad) {
        Verdict::Reject { reasons } => {
            let r = reasons
                .iter()
                .find(|r| matches!(r, RejectReason::ItemNotHeld { .. }))
                .expect("ItemNotHeld");
            match r {
                RejectReason::ItemNotHeld { entity, held_by, .. } => {
                    assert_eq!(entity, "player");
                    assert_eq!(held_by, &vec!["alice".to_string()]);
                }
                _ => unreachable!(),
            }
            let ja = r.localize(crate::Lang::Ja);
            assert!(ja.contains("alice") && ja.contains("give_item") && ja.contains("remove_item"), "{ja}");
            let en = r.localize(crate::Lang::En);
            assert!(en.contains("alice") && en.contains("give_item"), "{en}");
        }
        Verdict::Accept => panic!("NPC が持つ物への remove_item を受理してはならない"),
    }

    // 文面どおり give_item で戻してから remove_item を並べれば同一ターンで通る。
    let good = d(vec![
        StateOp::GiveItem { from: "alice".into(), to: "player".into(), item: "flower".into() },
        StateOp::RemoveItem { item: "flower".into() },
    ]);
    assert!(matches!(adjudicate(&s, &sc, &good), Verdict::Accept));
    apply(&mut s, &sc, &good).unwrap();
    assert!(!s.has_item("alice", "flower") && !s.has_item("player", "flower"));
}

/// 【幻のキャラ遮断】存在しない entity には渡せない (閉世界)。
#[test]
fn cannot_give_to_unknown_entity() {
    let sc = gift();
    let mut s = sc.initial_state(7);
    apply(&mut s, &sc, &d(vec![StateOp::AddItem { item: "flower".into() }])).unwrap();
    let v = adjudicate(&s, &sc, &d(vec![StateOp::GiveItem {
        from: PLAYER.into(),
        to: "ghost".into(),
        item: "flower".into(),
    }]));
    match v {
        Verdict::Reject { reasons } => assert!(reasons
            .iter()
            .any(|r| matches!(r, RejectReason::UnknownEntity { entity } if entity == "ghost"))),
        Verdict::Accept => panic!("幻のキャラへの譲渡を受理してはならない"),
    }
}
