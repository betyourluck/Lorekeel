//! 禁忌 (taboos) とトリガー (連鎖・repeatable・遅延イベント)。

use super::*;

// -------------------------------------------------------------------------
// 硬い禁忌 PoC (Phase B): キャラは自分の禁忌を破れない (正本 > 文章力 のキャラ版)
// -------------------------------------------------------------------------

/// 【禁忌の強制】アリスの禁忌 (豚肉を断つ=flag alice_ate_pork) を立てる delta は却下。
#[test]
fn taboo_blocks_violating_delta() {
    let sc = route();
    let s = sc.initial_state(7);
    // op 単体は合法 (allowed_flags に在り gate も Always) だが、taboo が真化するので却下。
    let v = adjudicate(
        &s,
        &sc,
        &d(vec![StateOp::SetFlag { key: "alice_ate_pork".into(), value: true }]),
    );
    match v {
        Verdict::Reject { reasons } => assert!(reasons
            .iter()
            .any(|r| matches!(r, RejectReason::TabooViolated { entity } if entity == "alice"))),
        Verdict::Accept => panic!("禁忌を破る delta を受理してはならない"),
    }
}

/// 【禁忌の原子性】禁忌を破る op を含むデルタは全体却下、合法 op の効果も適用されない。
#[test]
fn taboo_violation_is_atomic() {
    let sc = route();
    let mut s = sc.initial_state(7);
    let delta = d(vec![
        StateOp::AdjustStat { entity: "alice".into(), key: "好感度".into(), delta: 10 }, // 合法
        StateOp::SetFlag { key: "alice_ate_pork".into(), value: true },                  // 禁忌
    ]);
    assert!(apply(&mut s, &sc, &delta).is_err());
    assert_eq!(s.stat_of("alice", "好感度"), 0, "却下なら好感度も動かない");
    assert!(!s.flag("alice_ate_pork"));
    assert_eq!(s.turn, 0);
}

/// 禁忌に無関係な合法 delta は通る (禁忌は無関係な行動を妨げない)。
#[test]
fn taboo_does_not_block_unrelated() {
    let sc = route();
    let mut s = sc.initial_state(7);
    apply(&mut s, &sc, &d(vec![StateOp::AdjustStat {
        entity: "alice".into(),
        key: "好感度".into(),
        delta: 10,
    }]))
    .expect("禁忌と無関係な好感度上昇は通る");
    assert_eq!(s.stat_of("alice", "好感度"), 10);
}

/// 【既定 entity】entity 省略のデルタ (LLM/YAML) は "player" に解決される。
#[test]
fn omitted_entity_defaults_to_player() {
    // entity を書かない (LLM/YAML が省略した) op は "player" に解決される。
    let op: StateOp = serde_yaml::from_str("op: adjust_stat\nkey: hp\ndelta: -1").unwrap();
    match op {
        StateOp::AdjustStat { entity, .. } => assert_eq!(entity, PLAYER),
        other => panic!("adjust_stat であるべき: {other:?}"),
    }
}

/// 【原子性 × stat】不正 op を含むデルタは全体却下、stat も無傷。
#[test]
fn mixed_stat_delta_is_atomic() {
    let sc = trial();
    let mut s = sc.initial_state(42);
    let delta = d(vec![
        StateOp::AdjustStat { entity: PLAYER.into(), key: "str".into(), delta: 3 },   // 単体なら合法
        StateOp::ScaleStat { entity: PLAYER.into(), key: "gold".into(), num: 1, den: 0 }, // ゼロ除算で不正
    ]);
    assert!(apply(&mut s, &sc, &delta).is_err());
    assert_eq!(s.stat("str"), 12, "却下されたデルタは stat を変えない");
    assert_eq!(s.turn, 0);
}

// -------------------------------------------------------------------------
// 反応ビート PoC (Phase C): 禁忌の双対。真化を却下する代わりに真化で発火する。
// 「伏線が必ず回収される」をエンジンが保証する (LLM の忘却に依存しない)。
// -------------------------------------------------------------------------

/// 【発火】好感度が閾値 (30) を越えると trigger が発火し、効果と語りが返る。
#[test]
fn trigger_fires_on_threshold_and_applies_effect() {
    let sc = recall();
    let mut s = sc.initial_state(7);
    assert!(!s.flag("promise_remembered"));

    let out = apply(&mut s, &sc, &raise_affection(30)).expect("好感度上昇は合法");

    assert!(s.flag("promise_remembered"), "発火効果でフラグが立つ");
    assert!(
        out.fired.iter().any(|f| f.id == "recall_promise"),
        "recall_promise が発火したと返る"
    );
    assert!(
        out.fired.iter().any(|f| f.id == "recall_promise" && !f.narration.is_empty()),
        "語りの指示が載っている"
    );
    assert!(s.fired.contains("recall_promise"), "発火済みが latch される");
}

/// 【連鎖】効果が次の trigger の when を真化させ、同じ適用内で settle する。
/// 好感度 30 → recall_promise → (promise_remembered) → renew_vow → goal 到達。
#[test]
fn trigger_cascade_settles_in_one_apply() {
    let sc = recall();
    let mut s = sc.initial_state(7);
    assert!(!is_goal(&s, &sc));

    let out = apply(&mut s, &sc, &raise_affection(30)).expect("好感度上昇は合法");

    // 一度の適用で 2 つの反応ビートが連鎖発火する。
    let ids: Vec<&str> = out.fired.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, vec!["recall_promise", "renew_vow"], "authored 順に連鎖発火");
    assert!(s.flag("vow_renewed"));
    assert!(is_goal(&s, &sc), "連鎖の果てに goal (vow_renewed) 到達");
}

/// 【閾値未満】条件が成立しなければ発火しない。
#[test]
fn trigger_does_not_fire_below_threshold() {
    let sc = recall();
    let mut s = sc.initial_state(7);
    let out = apply(&mut s, &sc, &raise_affection(20)).expect("好感度上昇は合法");
    assert!(out.fired.is_empty(), "好感度 20 では発火しない");
    assert!(!s.flag("promise_remembered"));
    assert!(s.fired.is_empty());
}

/// 【once / latch】一度発火した trigger は、when が真のままでも二度と発火しない。
#[test]
fn trigger_fires_at_most_once() {
    let sc = recall();
    let mut s = sc.initial_state(7);
    apply(&mut s, &sc, &raise_affection(30)).unwrap(); // 1 回目: 連鎖発火
    assert!(s.fired.contains("recall_promise") && s.fired.contains("renew_vow"));

    // さらに好感度を上げても (when は依然真) 再発火しない。
    let out = apply(&mut s, &sc, &raise_affection(5)).expect("好感度上昇は合法");
    assert!(out.fired.is_empty(), "latch 済みなので再発火しない");
}

/// 【repeatable / 閾値ループ】`repeatable: true` のトリガーは latch されず、
/// カウンタが閾値に達するたびに発火する。効果でカウンタをリセットして繰り返す
/// (0→10 で他 stat を +1 しカウンタを 0 に戻す = ループ)。
#[test]
fn repeatable_trigger_loops_on_threshold_with_reset() {
    let sc = Scenario::from_yaml(concat!(
        "title: t\nstart: room\ninitial_stats: { charge: 0, level: 0 }\n",
        "allowed_flags: []\ngoal: { kind: always }\n",
        "triggers:\n",
        "  - id: levelup\n",
        "    repeatable: true\n",
        "    when: { kind: stat_at_least, entity: player, key: charge, value: 10 }\n",
        "    effects:\n",
        "      - { op: adjust_stat, entity: player, key: level, delta: 1 }\n",
        "      - { op: scale_stat, entity: player, key: charge, num: 0, den: 1 }\n", // charge を 0 にリセット
        "    narration: レベルアップ\n",
        "locations:\n  room: { description: d, items: {}, exits: [] }\n"
    ))
    .unwrap();
    let charge = |n: i64| {
        d(vec![StateOp::AdjustStat { entity: PLAYER.into(), key: "charge".into(), delta: n }])
    };

    // 1 回目: charge 0→10 で発火 → level +1、charge は 0 にリセット。
    let mut s = sc.initial_state(1);
    let o1 = apply(&mut s, &sc, &charge(10)).expect("charge 加算は合法");
    assert!(o1.fired.iter().any(|f| f.id == "levelup"), "閾値到達で発火");
    assert_eq!(s.stat("level"), 1, "効果で level +1");
    assert_eq!(s.stat("charge"), 0, "効果で charge を 0 にリセット");
    assert!(s.fired.is_empty(), "repeatable は永続 latch されない");

    // 2 回目: 再び charge を 10 まで上げると **また発火** する (once との違い)。
    let o2 = apply(&mut s, &sc, &charge(10)).expect("charge 加算は合法");
    assert!(o2.fired.iter().any(|f| f.id == "levelup"), "repeatable は閾値再到達で再発火");
    assert_eq!(s.stat("level"), 2, "2 周目で level +1");
    assert_eq!(s.stat("charge"), 0);
}

/// 【停止性】自己リセットしない repeatable トリガー (`when: always`) でも、1 回の apply (settle)
/// 内では高々 1 回しか発火しない = 無限ループしない。永続 latch しないので次ターンで再発火する。
#[test]
fn repeatable_trigger_fires_once_per_apply_and_terminates() {
    let sc = Scenario::from_yaml(concat!(
        "title: t\nstart: room\ninitial_stats: { ticks: 0 }\n",
        "allowed_flags: []\ngoal: { kind: always }\n",
        "triggers:\n",
        "  - id: tick\n",
        "    repeatable: true\n",
        "    when: { kind: always }\n", // 効果は when を偽化しない (常に真) = 無限ループの危険
        "    effects:\n",
        "      - { op: adjust_stat, entity: player, key: ticks, delta: 1 }\n",
        "locations:\n  room: { description: d, items: {}, exits: [] }\n"
    ))
    .unwrap();
    let mut s = sc.initial_state(1);

    // 空デルタでも apply は settle を回す。when=always だが settle 内は 1 回で停止する。
    let o1 = apply(&mut s, &sc, &d(vec![])).expect("空デルタは合法");
    assert_eq!(o1.fired.iter().filter(|f| f.id == "tick").count(), 1, "settle 内は高々 1 回 = 停止");
    assert_eq!(s.stat("ticks"), 1);

    // 次の apply (新しい settle) でまた 1 回発火する (永続 latch しない)。
    apply(&mut s, &sc, &d(vec![])).expect("空デルタは合法");
    assert_eq!(s.stat("ticks"), 2, "次ターンで再発火 (repeatable)");
}

/// 【スケジュール発火】record_turn で「〇〇したターン」を刻み、turns_since gate で
/// 「そこから N ターン後」に別イベントを発火する (遅延イベントのプリミティブ)。
#[test]
fn record_turn_and_turns_since_schedule_delayed_event() {
    let sc = Scenario::from_yaml(concat!(
        "title: t\nstart: room\ninitial_stats: { trigger_x: 0, x_turn: 0 }\n",
        "allowed_flags: [x_done, event_done]\n",
        "goal: { kind: flag_is, key: event_done, value: true }\n",
        "triggers:\n",
        "  - id: mark_x\n", // 〇〇 (trigger_x を上げる) → フラグ + そのターンを刻む
        "    when: { kind: stat_at_least, entity: player, key: trigger_x, value: 1 }\n",
        "    effects:\n",
        "      - { op: set_flag, key: x_done, value: true }\n",
        "      - { op: record_turn, key: x_turn }\n",
        "  - id: delayed\n", // x_done かつ X から 3 ターン経過で発火
        "    when: { kind: all, of: [\n",
        "        { kind: flag_is, key: x_done, value: true },\n",
        "        { kind: turns_since, key: x_turn, turns: 3 } ] }\n",
        "    effects: [ { op: set_flag, key: event_done, value: true } ]\n",
        "    narration: 三日が過ぎた。\n",
        "locations:\n  room: { description: d, items: {}, exits: [] }\n"
    ))
    .unwrap();
    let mut s = sc.initial_state(1);

    // X を起こす apply: trigger_x +1 → mark_x 発火 → x_turn に現在ターンを刻む。
    let o = apply(
        &mut s,
        &sc,
        &d(vec![StateOp::AdjustStat { entity: PLAYER.into(), key: "trigger_x".into(), delta: 1 }]),
    )
    .expect("trigger_x 加算は合法");
    assert!(o.fired.iter().any(|f| f.id == "mark_x"), "X で mark_x 発火");
    assert!(s.flag("x_done"));
    assert_eq!(s.stat("x_turn"), i64::from(s.turn), "刻まれたのは現在ターン");
    assert!(!s.flag("event_done"), "まだ遅延イベントは発火しない");

    // 経過待ち: あと 2 ターンは発火しない (turns_since < 3)。
    for _ in 0..2 {
        let o = apply(&mut s, &sc, &d(vec![])).expect("空デルタは合法");
        assert!(o.fired.is_empty(), "3 ターン未満では発火しない");
        assert!(!s.flag("event_done"));
    }
    // 記録から 3 ターン後の apply で delayed が発火する。
    let o = apply(&mut s, &sc, &d(vec![])).expect("空デルタは合法");
    assert!(o.fired.iter().any(|f| f.id == "delayed"), "3 ターン経過で遅延イベント発火");
    assert!(s.flag("event_done"));
}

/// 【タイマー詐称遮断】LLM が record_turn でターンを刻もうとしても却下される
/// (GrantSkill/SetAttribute と同型の authored 専権)。
#[test]
fn llm_proposed_record_turn_is_rejected() {
    let sc = Scenario::from_yaml(concat!(
        "title: t\nstart: room\ninitial_stats: { x_turn: 0 }\nallowed_flags: []\n",
        "goal: { kind: always }\n",
        "locations:\n  room: { description: d, items: {}, exits: [] }\n"
    ))
    .unwrap();
    let s = sc.initial_state(1);
    let delta = d(vec![StateOp::RecordTurn { entity: PLAYER.into(), key: "x_turn".into() }]);
    match adjudicate(&s, &sc, &delta) {
        Verdict::Reject { reasons } => assert!(
            reasons
                .iter()
                .any(|r| matches!(r, RejectReason::TurnRecordNotAllowed { key, .. } if key == "x_turn")),
            "TurnRecordNotAllowed で却下されるべき"
        ),
        Verdict::Accept => panic!("LLM の record_turn は却下されるべき (タイマー詐称)"),
    }
}
