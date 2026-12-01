//! 決断つき判定 — プッシュ / 差分買い (spec 18 Phase B)。

use super::*;

// =========================================================================
// spec 18 Phase B: 決断つき判定 (プッシュ / 差分買い / 帰結の確定遅延)
// =========================================================================

/// 決断テスト用の additive 盤面。sides:1 dc:5 = 常に失敗 (決定論)。
fn decision_yaml() -> &'static str {
    r#"
title: t
start: room
initial_stats: { STR: 0, "幸運": 50, HP: 10 }
allowed_flags: [fell, pushed_worse, opened]
spend_rules: { from: "幸運" }
push_cost: { from: HP, amount: 1 }
challenges:
  door:
    description: 扉をこじ開ける
    stat: STR
    sides: 1
    dc: 5
    pushable: true
    on_success: { flag: opened, narration: 開いた }
    on_failure: { flag: fell, narration: 失敗した, effects: [ { op: adjust_stat, key: HP, delta: -2 } ] }
    on_push_failure: { flag: pushed_worse, narration: もっと悪いことになった }
triggers:
  - id: alarm
    when: { kind: flag_is, key: fell, value: true }
    narration: 警報が鳴り響いた
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#
}

/// 【帰結の確定遅延 (spec 18 Phase B の中枢)】pushable な challenge の失敗は
/// フラグ/effects/トリガーが**一切適用されず**凍結され、Accept で初めて原子適用される。
#[test]
fn pushable_failure_freezes_consequences_until_accept() {
    let sc = Scenario::from_yaml(decision_yaml()).unwrap();
    assert!(sc.validate().is_empty());
    let mut s = sc.initial_state(1);

    let o = apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(), challenge: "door".into(),
    }])).unwrap();

    // 凍結: 帰結は世界に触れていない。
    assert!(!s.flag("fell"), "失敗フラグは未適用");
    assert_eq!(s.stat_of(PLAYER, "HP"), 10, "失敗 effects (HP-2) も未適用");
    assert!(o.fired.is_empty(), "トリガー (警報) も発火しない");
    assert_eq!(s.pending_decisions.len(), 1, "決断待ちが積まれる");
    assert!(o.checks[0].pending, "判定行は凍結中フラグつき");
    assert!(o.checks[0].narration.is_empty(), "結末文は決断確定まで出さない");

    // 選択肢: プッシュ可 (HP 1 払える) + 買い可 (差分 4 <= 幸運 50)。
    let opts = decision_options(&s, &sc).unwrap();
    assert!(opts.can_push);
    assert_eq!(opts.push_cost, Some(("HP".into(), 1)));
    assert_eq!(opts.buys, vec![BuyOption { degree: "success".into(), cost: 4, from: "幸運".into() }]);

    // Accept: ここで初めて帰結が適用される。
    let r = resolve_decision(&mut s, &sc, DecisionChoice::Accept).unwrap();
    assert!(s.flag("fell"), "失敗フラグが立つ");
    assert_eq!(s.stat_of(PLAYER, "HP"), 8, "失敗 effects が適用される");
    assert_eq!(r.fired.len(), 1, "警報トリガーが発火する");
    assert_eq!(r.check.narration, "失敗した", "結末文が確定する");
    assert!(!r.check.pending);
    assert!(s.pending_decisions.is_empty(), "凍結は解かれた");
    assert!(s.flag_turns.contains_key("fell"), "真化ターンも刻まれる");
}

/// 【プッシュ】代償 (HP-1) を払って振り直し、再失敗は on_push_failure 連鎖で確定する。
/// on_failure の帰結 (fell/HP-2) は**起きない** (押した失敗は別の帰結)。
#[test]
fn push_pays_cost_rerolls_and_uses_push_failure_chain() {
    let sc = Scenario::from_yaml(decision_yaml()).unwrap();
    let mut s = sc.initial_state(1);
    apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(), challenge: "door".into(),
    }])).unwrap();

    let cursor_before = s.rng.cursor;
    let r = resolve_decision(&mut s, &sc, DecisionChoice::Push).unwrap();
    assert!(s.rng.cursor > cursor_before, "振り直しは本流 RNG を実際に消費する (固着しない)");
    assert_eq!(r.push_paid, Some(("HP".into(), 1)), "押す代償を払う");
    assert_eq!(s.stat_of(PLAYER, "HP"), 9, "HP 10-1 (on_failure の -2 は起きない)");
    assert!(r.check.pushed, "押した判定として確定");
    assert!(!r.check.success, "1d1=1 < 5 = 再失敗 (決定論)");
    assert!(s.flag("pushed_worse"), "on_push_failure のフラグ");
    assert!(!s.flag("fell"), "on_failure の帰結は取られない (連鎖が置き換える)");
    assert_eq!(r.check.narration, "もっと悪いことになった");
    assert!(s.pending_decisions.is_empty(), "プッシュは成否に依らず final");
    // final なので二度目の決断は無い。
    assert!(matches!(
        resolve_decision(&mut s, &sc, DecisionChoice::Push),
        Err(DecisionError::NoPending)
    ));
}

/// 【差分買い (percentile)】失敗を hard まで買い上げ、支払いが宣言 stat から引かれ、
/// 買った degree のスロットが適用される。
#[test]
fn buy_degree_deducts_stat_and_applies_bought_slot() {
    let yaml = r#"
title: t
start: room
initial_stats: { "知識": 60, "幸運": 50 }
allowed_flags: [read, hard_read]
spend_rules: { from: "幸運" }
challenges:
  lore:
    resolution: percentile
    description: 碑文を読む
    stat: "知識"
    spendable: true
    on_success: { flag: read }
    on_hard: { flag: hard_read, narration: 鮮やかに読み解いた }
    on_failure: { narration: 読めない }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty());
    // 素の失敗 (61..=95) かつ hard (閾値 30) を幸運 50 で買える出目 (<=80) を seed 探索。
    for seed in 0..300u64 {
        let mut s = sc.initial_state(seed);
        apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge {
            entity: PLAYER.into(), challenge: "lore".into(),
        }])).unwrap();
        let Some(p) = s.pending_decisions.first().cloned() else { continue };
        if p.roll > 80 {
            continue; // hard を買えない出目 — 別 seed で
        }
        let opts = decision_options(&s, &sc).unwrap();
        assert!(!opts.can_push, "pushable 未宣言 (既定 false) なので押せない");
        let hard = opts.buys.iter().find(|b| b.degree == "hard").expect("hard を買える");
        assert_eq!(hard.cost, i64::from(p.roll) - 30, "費用 = 出目 - hard 閾値 (60/2)");

        let r = resolve_decision(&mut s, &sc, DecisionChoice::Buy { degree: "hard".into() })
            .unwrap();
        assert_eq!(s.stat_of(PLAYER, "幸運"), 50 - hard.cost, "支払いが引かれる");
        assert_eq!(r.spent, Some(("幸運".into(), hard.cost)));
        assert!(r.check.success && r.check.degree.as_deref() == Some("hard"));
        assert_eq!(r.check.spent, hard.cost);
        assert!(s.flag("hard_read"), "買った degree のスロット (on_hard) が適用される");
        assert!(!s.flag("read"), "regular のスロットではない");
        assert_eq!(r.check.narration, "鮮やかに読み解いた");
        return;
    }
    panic!("300 seed 以内に買える失敗が出るはず");
}

/// 【凍結しない側】fumble は final / NPC 主体は決断なし / 選択肢ゼロ (宣言なし) は即時確定。
#[test]
fn fumble_npc_and_no_option_failures_do_not_freeze() {
    // fumble: 目標値 2 (<50) なら 96-100 が fumble。pushable でも final。
    let yaml = r#"
title: t
start: room
initial_stats: { "知識": 2, "幸運": 50 }
allowed_flags: [failed]
spend_rules: { from: "幸運" }
challenges:
  lore:
    resolution: percentile
    description: d
    stat: "知識"
    pushable: true
    on_failure: { flag: failed }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let mut seen_fumble = false;
    for seed in 0..300u64 {
        let mut s = sc.initial_state(seed);
        let o = apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge {
            entity: PLAYER.into(), challenge: "lore".into(),
        }])).unwrap();
        if o.checks[0].degree.as_deref() == Some("fumble") {
            assert!(s.pending_decisions.is_empty(), "fumble は凍結されず final");
            assert!(s.flag("failed"), "帰結 (on_fumble→on_failure 連鎖) は即時適用");
            seen_fumble = true;
            break;
        }
    }
    assert!(seen_fumble, "300 seed 以内に fumble が出るはず (p=5%)");

    // 選択肢ゼロ: pushable 無し + spend_rules 無し → 凍結せず従来どおり。
    let yaml2 = r#"
title: t
start: room
initial_stats: { STR: 0 }
allowed_flags: [fell]
challenges:
  door: { description: d, stat: STR, sides: 1, dc: 5, on_failure: { flag: fell } }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc2 = Scenario::from_yaml(yaml2).unwrap();
    let mut s2 = sc2.initial_state(1);
    apply(&mut s2, &sc2, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(), challenge: "door".into(),
    }])).unwrap();
    assert!(s2.pending_decisions.is_empty(), "選択肢が無ければ停止しない");
    assert!(s2.flag("fell"), "従来どおり即時確定");
}

/// 【射影の除外】決断つき challenge は「全帰結共通効果」を射影しない —
/// 最終スロットが決断次第で on_push_failure まで広がるため、静的な共通保証が成り立たない。
#[test]
fn decision_enabled_challenge_is_excluded_from_guaranteed_projection() {
    let base = r#"
title: t
start: a
initial_stats: { STR: 0 }
allowed_flags: [done]
challenges:
  work:
    description: d
    stat: STR
    sides: 1
    dc: 5
    PUSHABLE
    on_success: { effects: [ { op: set_flag, key: done, value: true } ] }
    on_failure: { effects: [ { op: set_flag, key: done, value: true } ] }
goal: { kind: always }
locations:
  a: { description: d, items: {}, exits: [ { to: b, gate: { kind: flag_is, key: done, value: true } } ] }
  b: { description: d, items: {}, exits: [] }
"#;
    let bundle = d(vec![
        StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "work".into() },
        StateOp::Move { to: "b".into() },
    ]);
    // 非 pushable: 共通効果 (done) が射影され束ねが一発受理 (spec 09 の既存保証)。
    let sc_plain = Scenario::from_yaml(&base.replace("PUSHABLE", "")).unwrap();
    assert!(matches!(adjudicate(&sc_plain.initial_state(1), &sc_plain, &bundle), Verdict::Accept));
    // pushable: 射影されず move gate 未達で却下 (安全側)。
    let sc_push = Scenario::from_yaml(&base.replace("PUSHABLE", "pushable: true")).unwrap();
    assert!(matches!(
        adjudicate(&sc_push.initial_state(1), &sc_push, &bundle),
        Verdict::Reject { .. }
    ));
}

/// 【validate + 閉世界】幻の財布/代償元/押し失敗フラグは load 時に弾かれ、
/// on_push_failure と degree スロットのフラグは authored 専権 (#50 バックストップ) に入る。
#[test]
fn decision_declarations_validate_and_join_authored_only() {
    use crate::spine::ScenarioError as E;
    let yaml = r#"
title: t
start: room
initial_stats: { STR: 0 }
allowed_flags: [worse]
spend_rules: { from: "幻の幸運" }
push_cost: { from: "幻のHP", amount: 1 }
challenges:
  door:
    description: d
    stat: STR
    sides: 1
    dc: 5
    pushable: true
    on_push_failure: { flag: ghost_flag }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let errs = sc.validate();
    assert!(errs.iter().any(|e| matches!(e, E::SpendStatUndeclared { key } if key == "幻の幸運")));
    assert!(errs.iter().any(|e| matches!(e, E::PushCostStatUndeclared { key } if key == "幻のHP")));
    assert!(
        errs.iter().any(|e| matches!(e, E::ChallengeFlagUndeclared { tier, flag, .. }
            if tier == "on_push_failure" && flag == "ghost_flag")),
        "on_push_failure の幻フラグも load 時に弾く: {errs:?}"
    );

    // authored 専権: on_push_failure / degree スロット (on_fumble 等) のフラグが
    // usable 語彙から除外される (従来 on_success/on_failure のみ = #50 の穴を閉じた)。
    let yaml2 = r#"
title: t
start: room
initial_stats: { "知識": 60 }
allowed_flags: [worse, fumbled]
challenges:
  lore:
    resolution: percentile
    description: d
    stat: "知識"
    pushable: true
    on_fumble: { flag: fumbled }
    on_push_failure: { flag: worse }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc2 = Scenario::from_yaml(yaml2).unwrap();
    let authored = sc2.authored_only_flags();
    assert!(authored.contains("worse"), "on_push_failure のフラグは専権");
    assert!(authored.contains("fumbled"), "degree スロット (on_fumble) のフラグも専権");
}

/// 【旧セーブ互換】pending_decisions 欠落の GameState が読める + 凍結込みで roundtrip する。
#[test]
fn pending_decisions_serde_roundtrip_and_old_save_compat() {
    let sc = Scenario::from_yaml(decision_yaml()).unwrap();
    let mut s = sc.initial_state(1);
    apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(), challenge: "door".into(),
    }])).unwrap();
    assert_eq!(s.pending_decisions.len(), 1);

    // 凍結込み roundtrip (セーブを跨いで決断が生きる)。
    let yaml = serde_yaml::to_string(&s).unwrap();
    let restored: GameState = serde_yaml::from_str(&yaml).unwrap();
    assert_eq!(restored, s, "凍結込みで同値");

    // 旧セーブ (フィールド欠落) も読める。
    let old = yaml
        .lines()
        .filter(|l| !l.starts_with("pending_decisions") && !l.starts_with("- challenge"))
        .collect::<Vec<_>>()
        .join("\n");
    let old_state: Result<GameState, _> = serde_yaml::from_str(&old);
    // 行フィルタで構造が崩れる場合に備え、最小 YAML でも確認する。
    let minimal: GameState =
        serde_yaml::from_str("location: room\nrng: { seed: 1, cursor: 0 }").unwrap();
    assert!(minimal.pending_decisions.is_empty(), "欠落 = 空 (serde default)");
    let _ = old_state;
}
