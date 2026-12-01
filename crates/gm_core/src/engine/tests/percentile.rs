//! d100 ロールアンダー (spec 16)。

use super::*;

/// 【spec 16 Phase A: degree 純関数のエッジ行列 (査読 Nit)】target×roll の境界を固定する。
/// critical=01 は target 0 でも成功 / fumble 帯は target<50 で 96-100・>=50 で 100 のみ /
/// 整数除算の端 / 判定順は critical 先勝ち。
#[test]
fn percentile_degree_edge_matrix() {
    use super::percentile_degree as deg;
    // target=0: 01 だけが成功 (critical)。96-100 は fumble、他は failure。
    assert_eq!(deg(1, 0), ("critical", true));
    assert_eq!(deg(2, 0), ("failure", false));
    assert_eq!(deg(96, 0), ("fumble", false));
    assert_eq!(deg(99, 0), ("fumble", false));
    assert_eq!(deg(100, 0), ("fumble", false));
    // target=1: extreme/hard 帯は 0 (整数除算) → 01 は critical、02 は failure。
    assert_eq!(deg(1, 1), ("critical", true));
    assert_eq!(deg(2, 1), ("failure", false));
    // target=49 (<50): 96 は fumble。2 は extreme (49/5=9)。
    assert_eq!(deg(2, 49), ("extreme", true));
    assert_eq!(deg(96, 49), ("fumble", false));
    assert_eq!(deg(99, 49), ("fumble", false));
    // target=50 (>=50): 96 は failure に降格、100 だけ fumble。帯: 10/25/50。
    assert_eq!(deg(2, 50), ("extreme", true));
    assert_eq!(deg(10, 50), ("extreme", true));
    assert_eq!(deg(11, 50), ("hard", true));
    assert_eq!(deg(25, 50), ("hard", true));
    assert_eq!(deg(26, 50), ("regular", true));
    assert_eq!(deg(50, 50), ("regular", true));
    assert_eq!(deg(51, 50), ("failure", false));
    assert_eq!(deg(96, 50), ("failure", false));
    assert_eq!(deg(100, 50), ("fumble", false));
    // target=100: roll=100 は常に fumble。99 は regular (hard 帯 50 超)。
    assert_eq!(deg(2, 100), ("extreme", true));
    assert_eq!(deg(20, 100), ("extreme", true));
    assert_eq!(deg(50, 100), ("hard", true));
    assert_eq!(deg(99, 100), ("regular", true));
    assert_eq!(deg(100, 100), ("fumble", false));
    // 負の target でも 01 は成功 (安全側)。
    assert_eq!(deg(1, -5), ("critical", true));
    assert_eq!(deg(2, -5), ("failure", false));
}

/// 【spec 16 Phase A: check_under】d100 ロールアンダーの即興判定。目標値 = stat 現在値、
/// 出目も degree もエンジンが決める。幻技能は UnknownStat で却下。
#[test]
fn check_under_computes_degree_and_rejects_unknown_stat() {
    let sc = Scenario::from_yaml(concat!(
        "title: t\nstart: r\n",
        "initial_stats: { 目星: 60 }\n",
        "locations:\n  r: { description: d, items: {}, exits: [] }\n",
        "goal: { kind: always }\n"
    ))
    .unwrap();
    // seed 2 の初回 d100 = 11 (実測)。60/5=12 なので extreme 成功。
    let mut s = sc.initial_state(2);
    let out = apply(&mut s, &sc, &d(vec![StateOp::CheckUnder {
        entity: "player".into(),
        key: "目星".into(),
    }]))
    .unwrap();
    let c = &out.checks[0];
    assert_eq!((c.sides, c.roll, c.dc, c.total), (100, 11, 60, 11));
    assert_eq!(c.degree.as_deref(), Some("extreme"));
    assert!(c.success);
    assert_eq!(c.modifier, 0, "即興 check_under に修正は無い");

    // 幻技能 (未宣言 stat) は却下 — 閉世界 (既存 Check と同一)。
    let v = adjudicate(&s, &sc, &d(vec![StateOp::CheckUnder {
        entity: "player".into(),
        key: "図書館".into(),
    }]));
    assert!(matches!(v, Verdict::Reject { .. }), "未宣言 stat の check_under は却下");
}

/// 【spec 16 Phase B+C: percentile challenge と可変量ダイス】SAN チェック「1/1d6」を
/// 成功/失敗/fumble/degree スロットの経路で実証。roll_stat は clamp され決定論。
#[test]
fn percentile_challenge_degree_slots_fallback_and_roll_stat() {
    let yaml = concat!(
        "title: t\nstart: r\n",
        "allowed_flags: [seen]\n",
        "initial_stats: { SAN: 60 }\n",
        "challenges:\n",
        "  san_check:\n",
        "    resolution: percentile\n",
        "    stat: SAN\n",
        "    on_success:\n",
        "      effects: [ { op: adjust_stat, key: SAN, delta: -1 } ]\n",
        "    on_failure:\n",
        "      narration: 悲鳴が漏れた。\n",
        "      effects: [ { op: roll_stat, key: SAN, count: 1, sides: 6, negate: true } ]\n",
        "locations:\n  r: { description: d, items: {}, exits: [] }\n",
        "goal: { kind: always }\n"
    );
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    let atk = |s: &mut GameState, sc: &Scenario| {
        apply(s, sc, &d(vec![StateOp::AttemptChallenge {
            entity: "player".into(),
            challenge: "san_check".into(),
        }]))
        .unwrap()
    };

    // 成功経路 (seed 19: d100=37 <= 60 = regular)。1 だけ減る。
    let mut s = sc.initial_state(19);
    let out = atk(&mut s, &sc);
    assert_eq!(out.checks[0].degree.as_deref(), Some("regular"));
    assert_eq!(s.stat_of("player", "SAN"), 59, "成功は固定 -1");
    assert!(out.stat_rolls.is_empty(), "成功側に可変量ダイスは無い");

    // 失敗経路 (seed 1: d100=66 > 60 = failure)。1d6 が引かれ、出目が監査記録に載る。
    let mut s = sc.initial_state(1);
    let out = atk(&mut s, &sc);
    assert_eq!(out.checks[0].degree.as_deref(), Some("failure"));
    assert_eq!(out.checks[0].narration, "悲鳴が漏れた。", "帰結ナレーションは毎回・同ターン");
    let sr = &out.stat_rolls[0];
    assert_eq!((sr.count, sr.sides, sr.rolls.len()), (1, 6, 1));
    assert!((1..=6).contains(&sr.rolls[0]));
    assert_eq!(sr.amount, -i64::from(sr.rolls[0]), "negate で符号反転した意図量");
    assert_eq!(s.stat_of("player", "SAN"), 60 + sr.amount, "SAN に出目分が反映される");
    // 決定論: 同 seed 同減少。
    let mut s2 = sc.initial_state(1);
    let _ = atk(&mut s2, &sc);
    assert_eq!(s.stat_of("player", "SAN"), s2.stat_of("player", "SAN"));

    // clamp: SAN 3 (min 0 糖衣) で失敗しても負にならない。
    let low = yaml.replace("SAN: 60", "SAN: 3");
    let sc_low = Scenario::from_yaml(&low).unwrap();
    let mut s = sc_low.initial_state(1); // d100=66 > 3 = failure → 1d6 減
    let out = atk(&mut s, &sc_low);
    assert!(s.stat_of("player", "SAN") >= 0, "0 クランプ (帳簿は負にならない)");
    assert!(out.checks[0].degree.is_some());

    // fumble フォールバック (SAN 40 < 50, seed 13: d100=96 = fumble)。on_fumble 無し →
    // on_failure に落ちる (narration も効果も failure のもの)。
    let mid = yaml.replace("SAN: 60", "SAN: 40");
    let sc_mid = Scenario::from_yaml(&mid).unwrap();
    let mut s = sc_mid.initial_state(13);
    let out = atk(&mut s, &sc_mid);
    assert_eq!(out.checks[0].degree.as_deref(), Some("fumble"));
    assert_eq!(out.checks[0].narration, "悲鳴が漏れた。", "on_fumble 無しは on_failure へ");
    assert!(!out.stat_rolls.is_empty(), "failure の 1d6 が使われる");

    // degree スロット優先 (seed 8: d100=23 <= 30 = hard)。on_hard があればそれが勝つ。
    let slotted = yaml.replace(
        "    on_success:",
        "    on_hard:\n      flag: seen\n    on_success:",
    );
    let sc_slot = Scenario::from_yaml(&slotted).unwrap();
    let mut s = sc_slot.initial_state(8);
    let out = atk(&mut s, &sc_slot);
    assert_eq!(out.checks[0].degree.as_deref(), Some("hard"));
    assert_eq!(s.flags.get("seen"), Some(&true), "hard は on_hard のフラグを使う");
    assert_eq!(s.stat_of("player", "SAN"), 60, "on_hard が勝つので on_success の -1 は乗らない");

    // critical のフォールバック (seed 29: d100=1)。degree スロット無し → on_success へ。
    let mut s = sc.initial_state(29);
    let out = atk(&mut s, &sc);
    assert_eq!(out.checks[0].degree.as_deref(), Some("critical"));
    assert_eq!(s.stat_of("player", "SAN"), 59, "critical は on_success へフォールバック");
}

/// 【spec 16 Phase C: 専権】LLM の roll_stat 提案は却下される (ダメージ量の捏造遮断)。
/// state は無傷 (原子性)。
#[test]
fn llm_proposed_roll_stat_is_rejected() {
    let sc = Scenario::from_yaml(concat!(
        "title: t\nstart: r\n",
        "initial_stats: { hp: 10 }\n",
        "locations:\n  r: { description: d, items: {}, exits: [] }\n",
        "goal: { kind: always }\n"
    ))
    .unwrap();
    let mut s = sc.initial_state(1);
    let err = apply(&mut s, &sc, &d(vec![StateOp::RollStat {
        entity: "player".into(),
        key: "hp".into(),
        count: 1,
        sides: 8,
        bonus: 0,
        negate: true,
    }]))
    .unwrap_err();
    let Verdict::Reject { reasons } = err else { panic!("Reject であること") };
    assert!(
        reasons.iter().any(|r| matches!(r, RejectReason::StatRollNotAllowed { .. })),
        "StatRollNotAllowed で名指し: {reasons:?}"
    );
    assert_eq!(s.stat_of("player", "hp"), 10, "state 無傷");
}

/// 【spec 16: 形の validate】additive の sides 欠落 / percentile の stat 欠落・sides 指定・
/// tiers 併用 / roll_stat のゼロダイス、を load 時に名指しで弾く。
#[test]
fn validate_rejects_percentile_and_roll_stat_shapes() {
    use crate::spine::ScenarioError as E;
    let base = |challenge_yaml: &str| {
        Scenario::from_yaml(&format!(
            "title: t\nstart: r\ninitial_stats: {{ SAN: 50 }}\nchallenges:\n{challenge_yaml}locations:\n  r: {{ description: d, items: {{}}, exits: [] }}\ngoal: {{ kind: always }}\n"
        ))
        .unwrap()
    };
    // additive で sides 欠落 (serde default 0) は ChallengeShapeInvalid。
    let sc = base("  c: { dc: 10 }\n");
    assert!(
        sc.validate().iter().any(|e| matches!(e, E::ChallengeShapeInvalid { .. })),
        "{:?}",
        sc.validate()
    );
    // percentile で stat 欠落。
    let sc = base("  c: { resolution: percentile }\n");
    assert!(sc.validate().iter().any(|e| matches!(e, E::PercentileChallengeShape { .. })));
    // percentile で sides 指定 (加算式との混同)。
    let sc = base("  c: { resolution: percentile, stat: SAN, sides: 100 }\n");
    assert!(sc.validate().iter().any(|e| matches!(e, E::PercentileChallengeShape { .. })));
    // percentile + tiers は二重クリティカル。
    let sc = base("  c:\n    resolution: percentile\n    stat: SAN\n    tiers:\n      crit: { natural: min }\n");
    assert!(sc.validate().iter().any(|e| matches!(e, E::TierWithPercentile { .. })));
    // trigger effects の roll_stat ゼロダイス。
    let sc = Scenario::from_yaml(concat!(
        "title: t\nstart: r\ninitial_stats: { SAN: 50 }\n",
        "triggers:\n",
        "  - id: bad\n",
        "    when: { kind: always }\n",
        "    effects: [ { op: roll_stat, key: SAN, count: 0, sides: 6 } ]\n",
        "locations:\n  r: { description: d, items: {}, exits: [] }\n",
        "goal: { kind: always }\n"
    ))
    .unwrap();
    assert!(
        sc.validate().iter().any(|e| matches!(e, E::RollStatShapeInvalid { .. })),
        "{:?}",
        sc.validate()
    );
}

/// 【spec 16: 全帰結共通効果の射影 (spec 09 の percentile 版)】全 degree が同じフラグに
/// 解決される percentile challenge は、そのフラグを前提にした move と同一 delta に束ねられる。
#[test]
fn percentile_shared_flag_projects_for_bundling() {
    let sc = Scenario::from_yaml(concat!(
        "title: t\nstart: r\n",
        "allowed_flags: [done]\n",
        "initial_stats: { SAN: 50 }\n",
        "challenges:\n",
        "  ritual:\n",
        "    resolution: percentile\n",
        "    stat: SAN\n",
        "    on_success: { flag: done }\n",
        "    on_failure: { flag: done }\n",
        "locations:\n",
        "  r:\n",
        "    description: d\n",
        "    items: {}\n",
        "    exits:\n",
        "      - to: next\n",
        "        gate: { kind: flag_is, key: done, value: true }\n",
        "  next: { description: d, items: {}, exits: [] }\n",
        "goal: { kind: always }\n"
    ))
    .unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    let mut s = sc.initial_state(1);
    // どの出目でも done は立つ = 判定と移動を 1 ターンに束ねられる。
    let out = apply(&mut s, &sc, &d(vec![
        StateOp::AttemptChallenge { entity: "player".into(), challenge: "ritual".into() },
        StateOp::Move { to: "next".into() },
    ]));
    assert!(out.is_ok(), "全帰結共通フラグは射影され束ねが受理される: {out:?}");
    assert_eq!(s.location, "next");
}
