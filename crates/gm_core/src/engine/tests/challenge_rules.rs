//! challenge の規則 — max_per_turn・requires / modifiers・entity 固定・tier 閾値・結末の narration / sound・複数ダイス。

use super::*;

/// 【ダイス→フラグ】challenge の通常成否 (total>=dc) でフラグが立つ。stat 有り=修正が乗り、
/// 【回数上限 (2026-09-01 実プレイ観察)】`max_per_turn` が同一ターンの積み増しを塞ぐ。
///
/// 動機は muse-spark が 1 ターンに 2 つの challenge を束ねた観察から見つけた穴 —
/// `attempt_challenge` は **LLM が選べる唯一の「authored 効果を持つ op」**で、同じ
/// challenge を N 回並べると帰結効果が N 倍になる (probe 実測: `on_success` に
/// `adjust_stat hp +5` を持つ challenge 5 回で hp 10 → 25 が受理された)。LLM は効果**量**を
/// 書けない (#23/#24) のに**回数で実質的に量を決められる**という抜けで、しかも沈黙する。
///
/// **`requires` では塞げない**ことも実測済み: ダイス op の帰結は非射影 (spec 09) なので
/// `requires: not(flag_is rested)` は同一デルタ 3 回を全部通し、次ターンだけ却下した。
/// 作者の持つ「一度きり」の粒度はターンで、その内側にバッチ 1 回ぶんの穴が開いていた。
///
/// **数えるのは (challenge, 主体) の組** — 仲間 2 人が同じ challenge に 1 回ずつ挑むのは
/// 正当なので、challenge 単位で数えると多人数卓 (spec 23) で偽の却下が生まれる。
#[test]
fn max_per_turn_caps_repeats_per_subject_within_one_delta() {
    let yaml = r#"
title: t
start: room
allowed_flags: [rested]
characters:
  ally: { name: 仲間, stats: { hp: { initial: 10, min: 0, max: 100 } } }
initial_stats: { hp: { initial: 10, min: 0, max: 100 } }
challenges:
  rest:
    description: 休む
    sides: 1
    dc: 1
    max_per_turn: 1
    on_success: { flag: rested, effects: [ { op: adjust_stat, key: hp, delta: 5 } ] }
  fill:
    description: 容器を満たす
    sides: 1
    dc: 1
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [], present: [ally] }
"#;
    let sc: Scenario = serde_yaml::from_str(yaml).unwrap();
    assert!(sc.lints().is_empty(), "0 でなければ lint は鳴らない");
    let s0 = sc.initial_state(1);
    let attempt = |who: &str| StateOp::AttemptChallenge {
        entity: who.to_string(),
        challenge: "rest".into(),
    };

    // 1 回は通る (既存の書き方は不変)。
    assert!(matches!(adjudicate(&s0, &sc, &d(vec![attempt(PLAYER)])), Verdict::Accept));

    // 同じ主体の 2 回目以降は却下 — 原子性ゆえデルタ全体が落ち、state は無傷。
    let reasons = match adjudicate(&s0, &sc, &d(vec![attempt(PLAYER), attempt(PLAYER)])) {
        Verdict::Reject { reasons } => reasons,
        Verdict::Accept => panic!("2 回目は却下されるべき"),
    };
    assert!(
        reasons.iter().any(|r| matches!(r,
            RejectReason::ChallengeExhausted { challenge, entity, max }
                if challenge == "rest" && entity == PLAYER && *max == 1)),
        "何をすれば通るかを語る理由が出る: {reasons:?}"
    );

    // **別の主体なら通る** (仲間 2 人が 1 回ずつ = 多人数卓の正当な形)。
    assert!(matches!(
        adjudicate(&s0, &sc, &d(vec![attempt(PLAYER), attempt("ally")])),
        Verdict::Accept
    ));

    // 上限を書いていない challenge は無制限のまま (既定 None = 後方互換)。
    let fill = |_: u32| StateOp::AttemptChallenge {
        entity: PLAYER.into(),
        challenge: "fill".into(),
    };
    assert!(matches!(
        adjudicate(&s0, &sc, &d(vec![fill(0), fill(1), fill(2)])),
        Verdict::Accept
    ), "容器 2 つに水を汲むような繰り返しは殺さない");

    // 上限内なら apply も従来どおり (効果は 1 回だけ乗る)。
    let mut st = s0.clone();
    apply(&mut st, &sc, &d(vec![attempt(PLAYER)])).unwrap();
    assert_eq!(st.entities[PLAYER]["hp"], 15, "1 回ぶんだけ効く");
}

/// 【max_per_turn: 0 は lint】一度も挑めない挑戦は「閉世界の破れ」ではないので load は
/// 拒否しないが、提示には出るのに必ず却下される (作者からは「たまに判定が出ない」に見える)。
#[test]
fn max_per_turn_zero_is_a_lint_not_a_load_error() {
    let yaml = r#"
title: t
start: room
allowed_flags: []
challenges:
  never: { description: 挑めない, sides: 1, dc: 1, max_per_turn: 0 }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc: Scenario = serde_yaml::from_str(yaml).unwrap();
    assert!(sc.validate().is_empty(), "load は拒否しない");
    assert!(
        sc.lints().iter().any(|l| matches!(l,
            crate::spine::ScenarioError::ChallengeMaxPerTurnZero { challenge } if challenge == "never")),
        "lint が名指しする: {:?}", sc.lints()
    );
}

/// stat 無し=修正0 の純粋ダイス (能力に依らない運試し)。sides:1 で出目を 1 に固定し決定論検証。
#[test]
fn challenge_outcomes_set_flags_with_and_without_stat() {
    let yaml = r#"
title: t
start: room
initial_stats: { STR: 5 }
allowed_flags: [won, lost, luck_win, luck_lose]
challenges:
  power: { description: 力で押す, stat: STR, sides: 1, dc: 6, on_success: { flag: won }, on_failure: { flag: lost } }
  luck:  { description: 運任せ, sides: 1, dc: 6, on_success: { flag: luck_win }, on_failure: { flag: luck_lose } }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "on_success/on_failure フラグ宣言済で健全");
    let mut s = sc.initial_state(1);

    // 能力あり: 1d1(=1) + STR5 = 6 >= 6 → 成功 → won。
    let o = apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "power".into() }])).unwrap();
    assert!(s.flag("won") && !s.flag("lost"), "stat 修正込みで成功 → on_success フラグ");
    assert_eq!(o.checks[0].modifier, 5, "stat 修正が乗る");

    // 能力なし: 1d1(=1) + 0 = 1 < 6 → 失敗 → luck_lose。
    let o2 = apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "luck".into() }])).unwrap();
    assert!(s.flag("luck_lose") && !s.flag("luck_win"), "stat 無し=修正0 → 失敗 → on_failure フラグ");
    assert_eq!(o2.checks[0].modifier, 0, "stat 無し = 修正 0 (能力に依らない純粋ダイス)");
}

/// 【挑戦の解禁(requires)と条件付き修正(modifiers)】導師の教え(flag)が無ければ秘奥義に挑めず
/// (ChallengeLocked)、教えを受ければ挑め、かつ +5 の有利が乗って勝ちやすくなる。
/// requires/when はいずれも純粋 Gate (flag/stat/attribute/skill どれでも可)。sides:1 で決定論。
#[test]
fn challenge_requires_gate_and_conditional_modifier() {
    let yaml = r#"
title: t
start: room
initial_stats: { STR: 5 }
allowed_flags: [taught, won]
challenges:
  secret:
    description: 秘奥義
    requires: { kind: flag_is, key: taught, value: true }
    stat: STR
    sides: 1
    dc: 11
    on_success: { flag: won }
    modifiers:
      - { when: { kind: flag_is, key: taught, value: true }, bonus: 5 }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty());
    let mut s = sc.initial_state(1);
    let attempt = || d(vec![StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "secret".into() }]);

    // B: 教えが無ければ requires 未達で挑めない (ChallengeLocked)。
    match adjudicate(&s, &sc, &attempt()) {
        Verdict::Reject { reasons } => assert!(
            reasons.iter().any(|r| matches!(r, RejectReason::ChallengeLocked { challenge, .. } if challenge == "secret")),
            "requires 未達なら ChallengeLocked: {reasons:?}"
        ),
        Verdict::Accept => panic!("requires 未達なら却下されるべき"),
    }

    // 教えを受ける。
    apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "taught".into(), value: true }])).unwrap();

    // A: 1d1(=1) + STR5 + 教え5 = 11 >= 11 → 成功 (修正5無しなら 6 で DC11 に届かない)。
    let o = apply(&mut s, &sc, &attempt()).unwrap();
    assert_eq!(o.checks[0].modifier, 10, "STR5 + 教えボーナス5 = 修正10");
    assert!(s.flag("won"), "教えの有利で DC を越えて成功 (修正が load-bearing)");
}

/// 【専権フラグの engine バックストップ (#50)】authored 専権フラグ (トリガー/challenge が書く)
/// への LLM set_flag は **true にも false にも**倒せない。従来この検査が無く、語彙除外は
/// prompt 層のみ = `value:false` は素通り受理だった — 実測 (1ldk): GM が「退勤」の意味論で
/// [set_flag 会社=false, move(gate:会社==true)] を束ね、**射影の中で自分の move を壊して**
/// 「画面は true なのに『true が必要』で却下」の怪奇を毎日再演。単独提案なら authored 機構を
/// 静かに妨害できた (grant_skill/set_attribute と同じ防衛線がフラグには欠けていた)。
#[test]
fn llm_cannot_set_authored_only_flags_either_direction() {
    let yaml = r#"
title: t
start: office
allowed_flags: [会社で仕事をする, 挨拶した]
triggers:
  - id: work_start
    when: { kind: location_is, at: office }
    effects:
      - { op: set_flag, key: 会社で仕事をする, value: true }
goal: { kind: always }
locations:
  office:
    description: d
    items: {}
    exits:
      - { to: home, gate: { kind: flag_is, key: 会社で仕事をする, value: true } }
  home: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let mut s = sc.initial_state(1);
    // トリガー効果は従来どおり書ける (apply_ops 直行 = authored 信頼)。
    apply(&mut s, &sc, &d(vec![])).unwrap();
    assert!(s.flag("会社で仕事をする"), "authored トリガーは専権フラグを書ける");

    // LLM の false 倒し (退勤の意味論) は却下 — 単独でも束ねでも state を汚せない。
    let clock_out = d(vec![StateOp::SetFlag { key: "会社で仕事をする".into(), value: false }]);
    match adjudicate(&s, &sc, &clock_out) {
        Verdict::Reject { reasons } => assert!(
            reasons.iter().any(|r| matches!(r, RejectReason::FlagAuthoredOnly { key, .. } if key == "会社で仕事をする")),
            "専権フラグの false 倒しを却下: {reasons:?}"
        ),
        Verdict::Accept => panic!("専権フラグへの set_flag false は却下されるべき (#50)"),
    }
    // true 立ても同様に却下 (先取りの遮断)。
    let preempt = d(vec![StateOp::SetFlag { key: "会社で仕事をする".into(), value: true }]);
    assert!(matches!(adjudicate(&s, &sc, &preempt), Verdict::Reject { .. }));

    // #50 の self-sabotage 再現: [set_flag false, move] — 従来は set_flag が射影に乗り
    // move が「true が必要」で落ちた (画面は true なのに)。今は set_flag 自体が却下され、
    // move は無傷の射影で評価される (却下理由が正しい原因を名指しする)。
    let sabotage = d(vec![
        StateOp::SetFlag { key: "会社で仕事をする".into(), value: false },
        StateOp::Move { to: "home".into() },
    ]);
    match adjudicate(&s, &sc, &sabotage) {
        Verdict::Reject { reasons } => {
            assert!(
                reasons.iter().any(|r| matches!(r, RejectReason::FlagAuthoredOnly { .. })),
                "真因 (専権フラグへの set_flag) が名指しされる: {reasons:?}"
            );
            assert!(
                !reasons.iter().any(|r| matches!(r, RejectReason::MoveGateUnmet { .. })),
                "却下 op は射影に乗らないので move は壊れない (誤診の除去): {reasons:?}"
            );
        }
        Verdict::Accept => panic!("却下されるべき"),
    }
    // 非専権フラグ (挨拶した) は従来どおり LLM が set_flag できる。
    let ok = d(vec![StateOp::SetFlag { key: "挨拶した".into(), value: true }]);
    assert!(matches!(adjudicate(&s, &sc, &ok), Verdict::Accept), "通常フラグは不変");
}

/// 【全帰結共通効果の射影】attempt_challenge の効果のうち on_success/on_failure の**両方**に
/// あるもの (=どの出目でも必ず起きる) は裁定の射影に乗る → [挑戦, その帰結を gate にした move]
/// の束ねが一発受理される (日次フラグを全帰結に書く作法の摩擦を機構ごと消す)。
/// 片側にしか無い効果 (帰結依存) は従来どおり非射影 = その gate の move は却下のまま
/// (「ダイスはターンを割る」原則は帰結依存の手に対して不変)。
#[test]
fn adjudication_projects_outcome_invariant_challenge_effects() {
    let yaml = r#"
title: t
start: office
allowed_flags: [会社で仕事をする, 好調]
challenges:
  work:
    sides: 20
    dc: 10
    on_success:
      effects:
        - { op: set_flag, key: 会社で仕事をする, value: true }
        - { op: set_flag, key: 好調, value: true }
    on_failure:
      effects:
        - { op: set_flag, key: 会社で仕事をする, value: true }
goal: { kind: always }
locations:
  office:
    description: d
    items: {}
    exits:
      - { to: home, gate: { kind: flag_is, key: 会社で仕事をする, value: true } }
      - { to: bar, gate: { kind: flag_is, key: 好調, value: true } }
  home: { description: d, items: {}, exits: [] }
  bar: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty());

    // 会社で仕事をする は全帰結共通 → 射影され、[挑戦, 帰宅] の束ねが一発受理。
    let mut s = sc.initial_state(1);
    let bundle = d(vec![
        StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "work".into() },
        StateOp::Move { to: "home".into() },
    ]);
    assert!(
        matches!(adjudicate(&s, &sc, &bundle), Verdict::Accept),
        "全帰結共通の効果は裁定時に確定扱い → 束ねが通る"
    );
    apply(&mut s, &sc, &bundle).unwrap();
    assert_eq!(s.location, "home", "適用でも移動まで一気に進む");
    assert!(s.flag("会社で仕事をする"));

    // 好調 は成功側にしか無い (帰結依存) → 非射影のまま。それを gate にした move は却下。
    let s2 = sc.initial_state(1);
    let gamble = d(vec![
        StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "work".into() },
        StateOp::Move { to: "bar".into() },
    ]);
    match adjudicate(&s2, &sc, &gamble) {
        Verdict::Reject { reasons } => assert!(
            reasons.iter().any(|r| matches!(r, RejectReason::MoveGateUnmet { to, .. } if to == "bar")),
            "帰結依存の効果は射影しない (ダイスはターンを割る): {reasons:?}"
        ),
        Verdict::Accept => panic!("成功限定の帰結を先取りした move は却下されるべき"),
    }
}

/// 【判定主体の authored 固定】`ChallengeDef.entity` があれば op の entity を**上書き**して
/// その entity の stat で振る — LLM は既定で player を主体にするため、NPC の stat を使う
/// challenge (裏でヒナの浮気判定等) が UnknownStat で毎回却下されていた (実プレイ発見)。
/// 「判定の素性は authored」の主体版。entity 省略 (=player) でも誤指定でも正しく振られる。
#[test]
fn challenge_authored_entity_overrides_op_entity() {
    let yaml = r#"
title: t
start: room
allowed_flags: [seen]
characters:
  hina: { name: ヒナ, stats: { 主人公❤: { initial: 50 } } }
challenges:
  hina_work:
    entity: hina
    stat: 主人公❤
    sides: 1
    dc: 51
    on_success: { flag: seen }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "hina は 主人公❤ を宣言済み: {:?}", sc.validate());
    let mut s = sc.initial_state(1);

    // LLM が entity を省略 (=player 既定) しても、authored 固定 (hina) で判定される。
    // player は 主人公❤ を持たないが、主体が hina に上書きされるので却下されない。
    let delta = d(vec![StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "hina_work".into() }]);
    assert!(matches!(adjudicate(&s, &sc, &delta), Verdict::Accept), "player 指定でも却下されない");
    let o = apply(&mut s, &sc, &delta).unwrap();
    let c = &o.checks[0];
    assert_eq!(c.entity, "hina", "実際に振った主体 (hina) が surface される");
    assert_eq!(c.modifier, 50, "hina の 主人公❤ (50) が修正に乗る");
    assert!(c.success, "1d1(1)+50=51 >= DC51");
    assert!(s.flag("seen"), "帰結フラグも通常どおり");
}

/// 【幻主体の load 時遮断】authored 判定主体が判定 stat を宣言していなければ validate が
/// ChallengeStatUndeclared で弾く (プレイ中の UnknownStat 却下でなく load 時に名指し)。
#[test]
fn validate_rejects_challenge_authored_entity_without_stat() {
    let yaml = r#"
title: t
start: room
characters:
  hina: { name: ヒナ }
challenges:
  hina_work: { entity: hina, stat: 主人公❤, sides: 6, dc: 3 }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(
        sc.validate().iter().any(|e| matches!(e,
            crate::spine::ScenarioError::ChallengeStatUndeclared { challenge, entity, stat }
                if challenge == "hina_work" && entity == "hina" && stat == "主人公❤")),
        "stat 未宣言の authored 主体を load 時に弾く: {:?}", sc.validate()
    );
}

/// 【tier の閾値 (at_most/at_least)】d100 のように sides が大きく min(=1) では滅多に発火しない盤面で、
/// 下位/上位帯を極にできる。自然出目そのもの (修正前) で判定。帯外の出目では発火しない。
/// 決定論 seed: 2→d100=11 (≤20), 3→54 (帯外), 13→96 (≥96)。
#[test]
fn tier_threshold_at_most_and_at_least_fire_on_band() {
    let yaml = r#"
title: t
start: room
allowed_flags: [fumbled, crit_hit]
challenges:
  strike:
    sides: 100
    dc: 50
    tiers:
      crit_fail: { natural: at_most, threshold: 20, flag: fumbled }
      crit:      { natural: at_least, threshold: 96, flag: crit_hit }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "1..=sides 内の閾値は健全");
    let attempt = || d(vec![StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "strike".into() }]);

    // 下位帯 (roll 11 <= 20) → crit_fail 発火。
    let mut lo = sc.initial_state(2);
    let o = apply(&mut lo, &sc, &attempt()).unwrap();
    assert_eq!(o.checks[0].roll, 11, "seed 2 で d100=11");
    assert_eq!(o.checks[0].tier.as_deref(), Some("crit_fail"), "roll 11 は at_most:20 帯");
    assert!(lo.flag("fumbled") && !lo.flag("crit_hit"), "下位帯フラグだけ立つ");

    // 上位帯 (roll 96 >= 96) → crit 発火。
    let mut hi = sc.initial_state(13);
    let o = apply(&mut hi, &sc, &attempt()).unwrap();
    assert_eq!(o.checks[0].roll, 96, "seed 13 で d100=96");
    assert_eq!(o.checks[0].tier.as_deref(), Some("crit"), "roll 96 は at_least:96 帯");
    assert!(hi.flag("crit_hit") && !hi.flag("fumbled"), "上位帯フラグだけ立つ");

    // 帯外 (roll 54) → どの tier にも該当せず発火なし。
    let mut mid = sc.initial_state(3);
    let o = apply(&mut mid, &sc, &attempt()).unwrap();
    assert_eq!(o.checks[0].roll, 54, "seed 3 で d100=54");
    assert_eq!(o.checks[0].tier, None, "帯外は極に該当しない");
    assert!(!mid.flag("fumbled") && !mid.flag("crit_hit"), "帯外はどのフラグも立たない");
}

/// 【tier 閾値の範囲外を load 時に弾く】at_most/at_least は 1..=sides の範囲でなければ
/// 常時発火/絶対不発火の幻値なので validate が TierThresholdOutOfRange を返す (min/max は検査不要)。
#[test]
fn validate_rejects_out_of_range_tier_threshold() {
    let mk = |tier: &str| {
        Scenario::from_yaml(&format!(
            "title: t\nstart: room\nallowed_flags: [f]\n\
             challenges:\n  c:\n    sides: 100\n    dc: 50\n    tiers:\n      t: {{ {tier}, flag: f }}\n\
             goal: {{ kind: always }}\n\
             locations:\n  room: {{ description: d, items: {{}}, exits: [] }}\n"
        ))
        .unwrap()
    };
    // 範囲外: sides=100 に対し 200 (常時発火) / 0 (絶対不発火) / 閾値欠落 (無制限)。
    for bad in [
        "natural: at_most, threshold: 200",
        "natural: at_least, threshold: 200",
        "natural: at_most, threshold: 0",
        "natural: at_most", // threshold 欠落
    ] {
        let errs = mk(bad).validate();
        assert!(
            errs.iter().any(|e| matches!(e, crate::spine::ScenarioError::TierThresholdOutOfRange { .. })),
            "{bad} は範囲外/欠落として弾く: {errs:?}"
        );
    }
    // 範囲内 (境界含む) と min/max (threshold 不要) は健全。
    for ok in [
        "natural: at_most, threshold: 1",
        "natural: at_most, threshold: 100",
        "natural: at_least, threshold: 100",
        "natural: min",
        "natural: max",
    ] {
        assert!(mk(ok).validate().is_empty(), "{ok} は健全なはず");
    }
}

/// 【インライン結末ナレーション】challenge の on_failure/on_success/tier に authored narration を
/// 付けると `CheckOutcome.narration` に載り、**繰り返す失敗でも毎回**出る (トリガーと違い latch しない)。
/// フラグ無しの失敗でも語れる。極(tier)の narration は通常成否より優先。
#[test]
fn challenge_outcome_narration_surfaces_every_attempt() {
    let yaml = r#"
title: t
start: room
initial_stats: { STR: 0 }
allowed_flags: [opened]
challenges:
  pick:
    stat: STR
    sides: 1
    dc: 6
    on_success: { flag: opened, narration: 錠が外れた。 }
    on_failure: { narration: 工具が滑る。 }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let mut s = sc.initial_state(1);
    let pick = || d(vec![StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "pick".into() }]);
    // 1d1(=1)+STR0 = 1 < 6 → 失敗。フラグ無しでも narration が出る。
    let o1 = apply(&mut s, &sc, &pick()).unwrap();
    assert!(!o1.checks[0].success);
    assert_eq!(o1.checks[0].narration, "工具が滑る。", "失敗のナレーションが出る");
    // 二度目の失敗でも**毎回**出る (latch されない = トリガーとの違い)。
    let o2 = apply(&mut s, &sc, &pick()).unwrap();
    assert_eq!(o2.checks[0].narration, "工具が滑る。", "繰り返す失敗でも毎回出る");
}

/// 【challenge の効果音 (2026-07-09)】on_success/on_failure/tier に `sound` (音声アセット ID)
/// を書ける — narration と同列の不透明 string で `CheckOutcome.sound` に載る (毎回・同ターン)。
/// 極 (tier) の sound があれば優先、無ければ通常成否の sound。素の判定は空。
#[test]
fn challenge_outcome_sound_surfaces_on_check() {
    let yaml = r#"
title: t
start: room
initial_stats: { STR: 0 }
allowed_flags: [opened]
challenges:
  pick:
    stat: STR
    sides: 1
    dc: 6
    on_success: { flag: opened, sound: unlock.wav }
    on_failure: { sound: fail.wav }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let mut s = sc.initial_state(1);
    let pick = || d(vec![StateOp::AttemptChallenge { entity: PLAYER.into(), challenge: "pick".into() }]);
    // 1d1(=1)+STR0 = 1 < 6 → 失敗。失敗の効果音 ID が CheckOutcome に載る。
    let o1 = apply(&mut s, &sc, &pick()).unwrap();
    assert!(!o1.checks[0].success);
    assert_eq!(o1.checks[0].sound, "fail.wav", "失敗の効果音が出る");
}

/// 【幻フラグ遮断】challenge の on_success/on_failure が立てるフラグも allowed_flags 宣言必須。
#[test]
fn validate_rejects_undeclared_challenge_outcome_flag() {
    let yaml = r#"
title: t
start: room
allowed_flags: []
challenges:
  c: { sides: 1, dc: 1, on_success: { flag: ghost } }
goal: { kind: always }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(
        sc.validate().iter().any(|e| matches!(e,
            crate::spine::ScenarioError::ChallengeFlagUndeclared { flag, tier, .. }
            if flag == "ghost" && tier == "on_success")),
        "未宣言の on_success フラグを validate が弾く: {:?}", sc.validate()
    );
}

/// 【複数ダイス×乗数 (3D6×5 系、2026-07-20)】challenge の出目を `{count}d{sides}×times` に
/// 一般化。乗算は素の合計だけに掛かり (修正は後から加算)、tier は素の合計で判定
/// (min=全部 1)。既定 1d/×1 は従来と完全一致 (後方互換)。
#[test]
fn challenge_multi_dice_with_multiplier() {
    let yaml = r#"
title: t
start: room
initial_stats: { BONUS: 7 }
allowed_flags: [botch]
challenges:
  gen:
    description: 3d1×5 (決定論)
    stat: BONUS
    count: 3
    sides: 1
    times: 5
    dc: 20
    tiers:
      slip: { natural: min, flag: botch, narration: 全部 1 だ。 }
goal: { kind: flag_is, key: never, value: true }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    let mut s = sc.initial_state(1);
    let o = apply(&mut s, &sc, &d(vec![StateOp::AttemptChallenge {
        entity: PLAYER.into(), challenge: "gen".into(),
    }])).unwrap();
    let c = &o.checks[0];
    assert_eq!((c.count, c.sides, c.times), (3, 1, 5), "素性が surface される");
    assert_eq!(c.roll, 3, "roll は素の合計 (3d1 = 3)");
    assert_eq!(c.total, 3 * 5 + 7, "合計×times + 修正 = 22");
    assert!(c.success, "22 >= DC20");
    assert_eq!(c.tier.as_deref(), Some("slip"), "min = 全部 1 (合計 == count) で tier 発火");
    assert!(s.flag("botch"));

    // percentile に count/times は書けない (1d100 固定)。
    let bad = r#"
title: t
start: room
initial_stats: { "知識": 60 }
allowed_flags: []
challenges:
  p: { resolution: percentile, description: d, stat: "知識", count: 3, times: 5 }
goal: { kind: flag_is, key: never, value: true }
locations:
  room: { description: d, items: {}, exits: [] }
"#;
    let sc2 = Scenario::from_yaml(bad).unwrap();
    assert!(
        sc2.validate().iter().any(|e| matches!(e,
            crate::spine::ScenarioError::PercentileChallengeShape { detail, .. }
            if detail.contains("count/times"))),
        "percentile への count/times は load 時に弾く"
    );
}
