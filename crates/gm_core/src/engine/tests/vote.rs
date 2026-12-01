//! 人狼盤面 (spec 06) — 配役・投票・秘匿属性。

use super::*;

/// 【ランダム役職割り当て (spec 06 Phase A)】`role_assignment` が seed **派生の専用
/// ストリーム** (role_rng) で役職を shuffle して attributes に配る。同 seed 同配役
/// (決定論・監査可能)、本流 `state.rng` は消費しない (配役の有無でプレイ中のダイス列が
/// 変わらない)、bookkeeping stat (各自の 生存=1・役職別カウンタ) を自動生成する。
/// 割り当てはエンジンの専権 — LLM は関与できない (「出目は正本」の配役版)。
#[test]
fn role_assignment_deals_roles_deterministically_without_touching_main_rng() {
    let yaml = r#"
title: t
start: village
role_assignment:
  key: 役職
  pool: { 人狼: 2, 占い師: 1, 村人: 3 }
  among: [player, alice, bob, chris, diana, eri]
characters:
  alice: { name: A }
  bob: { name: B }
  chris: { name: C }
  diana: { name: D }
  eri: { name: E }
locations:
  village: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "整合した role_assignment は健全: {:?}", sc.validate());
    let members = ["player", "alice", "bob", "chris", "diana", "eri"];

    let s1 = sc.initial_state(7);
    let s2 = sc.initial_state(7);
    let roles = |s: &GameState| -> Vec<String> {
        members
            .iter()
            .map(|e| s.attributes.get(*e).and_then(|a| a.get("役職")).cloned().unwrap_or_default())
            .collect()
    };
    // 決定論: 同 seed 同配役。
    assert_eq!(roles(&s1), roles(&s2), "同 seed は同配役 (再現・監査可能)");
    // 全員に配られ、人数が pool どおり。
    let mut counts: std::collections::BTreeMap<String, u32> = Default::default();
    for r in roles(&s1) {
        assert!(!r.is_empty(), "全員に役職が配られる");
        *counts.entry(r).or_insert(0) += 1;
    }
    assert_eq!(counts.get("人狼"), Some(&2));
    assert_eq!(counts.get("占い師"), Some(&1));
    assert_eq!(counts.get("村人"), Some(&3));
    // 本流 rng は無傷 (専用ストリーム)。
    assert_eq!(s1.rng.cursor, 0, "配役が本流のダイス列を消費しない");
    // seed を変えると配役が変わりうる (shuffle が効いている。20 seed 中 2 通り以上)。
    let distinct: std::collections::BTreeSet<Vec<String>> =
        (0..20).map(|seed| roles(&sc.initial_state(seed))).collect();
    assert!(distinct.len() >= 2, "seed で配役が変わる (shuffle 実効): {distinct:?}");
    // bookkeeping stat の自動生成 (更新は ResolveVote の専権 = Phase C)。
    for e in members {
        assert_eq!(s1.stat_of(e, "生存"), 1, "{e} の生存=1");
    }
    assert_eq!(s1.stat_of(PLAYER, "生存人狼数"), 2);
    assert_eq!(s1.stat_of(PLAYER, "生存占い師数"), 1);
    assert_eq!(s1.stat_of(PLAYER, "生存村人数"), 3);
}

/// spec 06 Phase C の共通盤面: 人狼1・村人3、昼は誰でも・夜は人狼のみ投票可、
/// 「開票する」フラグで ResolveVote トリガーが発火する。
const VOTE_BOARD: &str = r#"
title: t
start: v
allowed_flags: [投票フェーズ, 夜フェーズ, 開票する]
role_assignment: { key: 役職, pool: { 人狼: 1, 村人: 3 }, among: [player, alice, bob, chris] }
secret_attributes: [役職]
vote_rules:
  - when: { kind: flag_is, key: 投票フェーズ, value: true }
  - when: { kind: flag_is, key: 夜フェーズ, value: true }
    voter_attribute: { key: 役職, value: 人狼 }
characters:
  alice: { name: A }
  bob: { name: B }
  chris: { name: C }
triggers:
  - id: 開票
    when: { kind: flag_is, key: 開票する, value: true }
    effects: [{ op: resolve_vote }]
    narration: 票が読み上げられた。
locations:
  v: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;

/// 盤面から役職で entity を引く (shuffle 後の実際の配役を読む)。
fn by_role(s: &GameState, role: &str) -> Vec<String> {
    ["player", "alice", "bob", "chris"]
        .iter()
        .filter(|e| s.attribute_of(e, "役職") == role)
        .map(|e| e.to_string())
        .collect()
}

/// 【投票権 (spec 06 Phase C)】CastVote は vote_rules の**いずれかに合致**したときだけ
/// 受理される (デフォルト拒否)。昼 (投票フェーズ) は生存者なら誰でも、夜は
/// voter_attribute (役職=人狼) を満たす者だけ。死者は投票もされもしない。
#[test]
fn cast_vote_respects_vote_rules_default_deny() {
    let sc = Scenario::from_yaml(VOTE_BOARD).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    let mut s = sc.initial_state(3);
    let wolf = by_role(&s, "人狼").pop().unwrap();
    let villager = by_role(&s, "村人").pop().unwrap();
    let vote = |voter: &str, target: &str| {
        d(vec![StateOp::CastVote { voter: voter.into(), target: target.into() }])
    };

    // フェーズ外 = どの rule にも合致しない → デフォルト拒否。
    match adjudicate(&s, &sc, &vote(&villager, &wolf)) {
        Verdict::Reject { reasons } => assert!(
            reasons.iter().any(|r| matches!(r, RejectReason::VoteNotAllowed { .. })),
            "フェーズ外の票はデフォルト拒否: {reasons:?}"
        ),
        Verdict::Accept => panic!("rule 合致なしで票が通ってはならない"),
    }

    // 昼 (投票フェーズ): 誰でも投票できる。
    apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "投票フェーズ".into(), value: true }]))
        .unwrap();
    assert!(adjudicate(&s, &sc, &vote(&villager, &wolf)).is_accept(), "昼は村人も投票可");
    assert!(adjudicate(&s, &sc, &vote(&wolf, &villager)).is_accept(), "昼は人狼も投票可");

    // 夜: voter_attribute (人狼) を満たす者だけ。
    apply(
        &mut s,
        &sc,
        &d(vec![
            StateOp::SetFlag { key: "投票フェーズ".into(), value: false },
            StateOp::SetFlag { key: "夜フェーズ".into(), value: true },
        ]),
    )
    .unwrap();
    match adjudicate(&s, &sc, &vote(&villager, &wolf)) {
        Verdict::Reject { reasons } => assert!(
            reasons.iter().any(|r| matches!(r, RejectReason::VoteNotAllowed { .. })),
            "夜に村人の票は弾かれる: {reasons:?}"
        ),
        Verdict::Accept => panic!("夜に村人が襲撃票を入れられてはならない"),
    }
    assert!(adjudicate(&s, &sc, &vote(&wolf, &villager)).is_accept(), "夜の人狼は投票可");

    // 死者は投票できず、投票もされない。
    s.set_stat(&villager, "生存", 0);
    match adjudicate(&s, &sc, &vote(&wolf, &villager)) {
        Verdict::Reject { reasons } => assert!(
            reasons.iter().any(|r| matches!(
                r,
                RejectReason::EntityNotAlive { entity } if entity == &villager
            )),
            "死者への票は弾かれる: {reasons:?}"
        ),
        Verdict::Accept => panic!("死者に投票できてはならない"),
    }
}

/// 【HasVoted gate — 投票のイベント駆動終了 (#38)】タイマー駆動 (`turns_since 投票T`) だけ
/// だと「プレイヤーが誰も指名しないまま空開票で流れる」— プレイヤーの票を**イベント**として
/// 開票を発火できる純粋述語 `has_voted` を新設。resolve_vote が votes をリセットするので
/// gate は開票後に自然と偽へ戻り、repeatable トリガーは次サイクルで再武装する (リセット op 不要)。
#[test]
fn has_voted_gate_fires_execution_on_player_vote() {
    let sc = Scenario::from_yaml(
        r#"
title: t
start: v
allowed_flags: [投票フェーズ]
role_assignment: { key: 役職, pool: { 人狼: 1, 村人: 3 }, among: [player, alice, bob, chris] }
vote_rules:
  - when: { kind: flag_is, key: 投票フェーズ, value: true }
triggers:
  - id: execution
    repeatable: true
    when:
      kind: all
      of:
        - { kind: flag_is, key: 投票フェーズ, value: true }
        - { kind: has_voted }
    effects:
      - { op: resolve_vote }
      - { op: set_flag, key: 投票フェーズ, value: false }
    narration: 開票された。
characters:
  alice: { name: A }
  bob: { name: B }
  chris: { name: C }
locations:
  v: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#,
    )
    .unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    let mut s = sc.initial_state(3);
    // 投票フェーズはトリガー effects が閉じる = 専権フラグ (#50 で LLM set_flag は却下される)。
    // フェーズを開くのは authored 側の仕事なので、authored 効果相当の直接操作でセットアップする。
    s.flags.insert("投票フェーズ".into(), true);

    // NPC の票だけでは発火しない — プレイヤーの票がイベント。
    let out = apply(
        &mut s,
        &sc,
        &d(vec![StateOp::CastVote { voter: "alice".into(), target: "bob".into() }]),
    )
    .unwrap();
    assert!(out.fired.is_empty(), "player 未投票では開票しない: {:?}", out.fired);
    assert!(s.flag("投票フェーズ"), "フェーズは開いたまま");

    // プレイヤーの票が入った瞬間、同一 apply で開票 (処刑・票リセット・フェーズ閉じ) まで走る。
    let out = apply(
        &mut s,
        &sc,
        &d(vec![
            StateOp::CastVote { voter: "bob".into(), target: "alice".into() },
            StateOp::CastVote { voter: "player".into(), target: "bob".into() },
        ]),
    )
    .unwrap();
    assert!(
        out.fired.iter().any(|f| f.id == "execution"),
        "player の票で開票が発火: {:?}",
        out.fired
    );
    // 票: alice→bob (前ターン持ち越し), bob→alice, player→bob = bob 2票で処刑。
    assert_eq!(s.stat_of("bob", "生存"), 0, "最多得票の bob が死ぬ");
    assert!(s.votes.is_empty(), "開票で票はリセット = has_voted は自然に偽へ再武装");
    assert!(!s.flag("投票フェーズ"), "フェーズが閉じる");
}

/// 【投票の無い盤面 / 生存 stat の無い盤面 (実プレイ #35)】(a) `vote_rules` の無い盤面への
/// cast_vote は「この盤面に投票は無い」(VoteNotDeclared) で却下する — 実プレイでは
/// EntityNotAlive (「mayu は既に生存していない」) が出た: **未宣言の 生存 stat を 0=死者と
/// 誤読**していた。(b) `vote_rules` は有るが role_assignment (生存 seed) の無い盤面では、
/// 生存 stat を持たない entity は**生きている**扱いで投票できる (未宣言 = 生死の概念が無い
/// 盤面。従来は全員死者扱いで投票が構造的に不可能だった)。
#[test]
fn cast_vote_without_rules_or_survival_stats() {
    // (a) 投票機構ゼロの盤面 (合コン等) — 死亡理由でなく「投票が無い」で却下する。
    let sc = Scenario::from_yaml(
        r#"
title: t
start: v
characters:
  mayu: { name: M }
locations:
  v: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#,
    )
    .unwrap();
    let s = sc.initial_state(1);
    let vote = d(vec![StateOp::CastVote { voter: "mayu".into(), target: "player".into() }]);
    match adjudicate(&s, &sc, &vote) {
        Verdict::Reject { reasons } => {
            assert!(
                reasons.iter().any(|r| matches!(r, RejectReason::VoteNotDeclared)),
                "投票の無い盤面は VoteNotDeclared で名指し却下: {reasons:?}"
            );
            assert!(
                !reasons.iter().any(|r| matches!(r, RejectReason::EntityNotAlive { .. })),
                "生存 stat の無いキャラを死者と誤読しない: {reasons:?}"
            );
        }
        Verdict::Accept => panic!("投票機構の無い盤面で票が通ってはならない"),
    }

    // (b) vote_rules 有り + 生存 stat 無し (role_assignment 無し) — 未宣言は生存扱いで投票可。
    let sc2 = Scenario::from_yaml(
        r#"
title: t
start: v
vote_rules:
  - when: { kind: always }
characters:
  mayu: { name: M }
locations:
  v: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#,
    )
    .unwrap();
    let s2 = sc2.initial_state(1);
    let vote2 = d(vec![StateOp::CastVote { voter: "mayu".into(), target: "player".into() }]);
    assert!(
        adjudicate(&s2, &sc2, &vote2).is_accept(),
        "生存 stat 未宣言のキャラは生きている扱いで投票できる"
    );
}

/// 【開票 (spec 06 Phase C)】ResolveVote (authored トリガー専権) が集計し、最多得票者を
/// **一箇所で原子適用**で死亡させる: 生存=0 (正本) + presence false (表示投影) +
/// 役職カウンタ/優位 stat 再計算 + 票リセット。
#[test]
fn resolve_vote_tallies_kills_and_recalculates() {
    let sc = Scenario::from_yaml(VOTE_BOARD).unwrap();
    let mut s = sc.initial_state(3);
    let wolf = by_role(&s, "人狼").pop().unwrap();
    let voters: Vec<String> = ["player", "alice", "bob", "chris"]
        .iter()
        .filter(|e| **e != wolf)
        .map(|e| e.to_string())
        .collect();
    assert_eq!(s.stat_of(PLAYER, "生存者数"), 4, "初期の生存者数");

    // 昼フェーズで全員が人狼に投票 → 開票フラグでトリガーが resolve_vote を焚く。
    apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "投票フェーズ".into(), value: true }]))
        .unwrap();
    let mut ops: Vec<StateOp> = voters
        .iter()
        .map(|v| StateOp::CastVote { voter: v.clone(), target: wolf.clone() })
        .collect();
    ops.push(StateOp::SetFlag { key: "開票する".into(), value: true });
    apply(&mut s, &sc, &d(ops)).unwrap();

    assert_eq!(s.stat_of(&wolf, "生存"), 0, "最多得票の人狼が死亡 (正本)");
    assert_eq!(s.present_overrides.get(&wolf).map(|o| o.present()), Some(false), "presence へ投影 (退場)");
    assert_eq!(s.stat_of(PLAYER, "生存人狼数"), 0, "役職カウンタ再計算");
    assert_eq!(s.stat_of(PLAYER, "生存者数"), 3);
    assert_eq!(s.stat_of(PLAYER, "人狼優位"), -3, "優位 = 2×生存人狼数 − 生存者数");
    assert_eq!(s.stat_of(PLAYER, "村人優位"), 3, "優位 = 2×生存村人数 − 生存者数");
    assert!(s.votes.is_empty(), "開票後は票がリセットされる");
}

/// 【同数の抽選 (spec 06 Phase C)】同数は seed 派生の専用ストリーム (VOTE_RNG) で抽選 —
/// 同 seed 同結果の決定論。本流ダイス列は消費しない。
#[test]
fn resolve_vote_tie_break_is_deterministic_per_seed() {
    let run = || {
        let sc = Scenario::from_yaml(VOTE_BOARD).unwrap();
        let mut s = sc.initial_state(11);
        apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "投票フェーズ".into(), value: true }]))
            .unwrap();
        // 2 対 2 の同数: player/alice → bob、bob/chris → alice。
        apply(
            &mut s,
            &sc,
            &d(vec![
                StateOp::CastVote { voter: "player".into(), target: "bob".into() },
                StateOp::CastVote { voter: "alice".into(), target: "bob".into() },
                StateOp::CastVote { voter: "bob".into(), target: "alice".into() },
                StateOp::CastVote { voter: "chris".into(), target: "alice".into() },
                StateOp::SetFlag { key: "開票する".into(), value: true },
            ]),
        )
        .unwrap();
        let cursor = s.rng.cursor;
        let dead: Vec<String> = ["alice", "bob"]
            .iter()
            .filter(|e| s.stat_of(e, "生存") == 0)
            .map(|e| e.to_string())
            .collect();
        (dead, cursor)
    };
    let (dead1, cursor1) = run();
    let (dead2, _) = run();
    assert_eq!(dead1.len(), 1, "同数でも犠牲者はちょうど一人: {dead1:?}");
    assert_eq!(dead1, dead2, "同 seed の同数抽選は同結果 (決定論)");
    assert_eq!(cursor1, 0, "抽選は本流ダイス列を消費しない");
}

/// 【捏造遮断 (spec 06 Phase C)】LLM が resolve_vote を提案しても却下される
/// (authored トリガー専権の効果 op 第5例。開票結果は捏造できない)。
#[test]
fn llm_proposed_resolve_vote_is_rejected() {
    let sc = Scenario::from_yaml(VOTE_BOARD).unwrap();
    let s = sc.initial_state(3);
    match adjudicate(&s, &sc, &d(vec![StateOp::ResolveVote])) {
        Verdict::Reject { reasons } => assert!(
            reasons.iter().any(|r| matches!(r, RejectReason::VoteResolveNotAllowed)),
            "{reasons:?}"
        ),
        Verdict::Accept => panic!("LLM の開票提案は却下されるべき (開票の捏造遮断)"),
    }
}

/// 【宛先別秘匿 (spec 06 Phase B)】`secret_attributes` はゲーム的秘匿情報の属性キー
/// (役職等)。hidden_* (全提示層から隠す帳簿) とは別軸 — GM は全員分を見る (注記付き、
/// 提示は harness/app の責務)、プレイヤー UI は本人分のみ。engine は宣言を運ぶだけで
/// gate/トリガー評価は不変。キーはどこかで宣言済み (initial_attributes /
/// CharacterDef.attributes / role_assignment.key) 必須。
#[test]
fn secret_attributes_parse_and_validate_declaration() {
    let yaml = r#"
title: t
start: v
role_assignment: { key: 役職, pool: { 人狼: 1, 村人: 1 }, among: [player, alice] }
secret_attributes: [役職]
characters: { alice: { name: A } }
locations: { v: { description: d, items: {}, exits: [] } }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "role_assignment.key の秘匿は健全: {:?}", sc.validate());
    assert!(sc.secret_attributes.contains("役職"));

    // どこにも宣言されていないキーの秘匿は幻属性 → validate が弾く。
    let yaml = r#"
title: t
start: v
secret_attributes: [幽霊属性]
locations: { v: { description: d, items: {}, exits: [] } }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(
        sc.validate().iter().any(|e| matches!(e,
            crate::spine::ScenarioError::SecretAttributeUndeclared { key } if key == "幽霊属性")),
        "未宣言キーの秘匿を弾く: {:?}",
        sc.validate()
    );
}
