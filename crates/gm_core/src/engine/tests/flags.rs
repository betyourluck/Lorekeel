//! フラグ — 取得様式・authored 専権・真化ターン・flag_hints。

use super::*;

/// 【アイテムの取得様式 take: once/infinite/fixed】場所アイテムに 3 様式を宣言できる。
/// once (既定・旧 Gate 直書き形式もこれ) = 一度取ったら場所から無くなる (`taken_items` に
/// 記録、手放して戻っても再取得=複製は却下)。infinite (自販機のジュース等) = 何度でも取れる。
/// fixed (シャワー/リモコン等の備え付け) = 取得不可、却下理由が「取らずにその場で使える」を
/// LLM に説明する (self-repair で語り直しへ誘導)。
#[test]
fn item_take_modes_once_infinite_fixed() {
    let yaml = r#"
title: t
start: room
goal: { kind: location_is, at: exit }
locations:
  room:
    description: 部屋
    items:
      juice: { when: { kind: always }, take: infinite }
      rusty_key: { kind: always }
      shower: { take: fixed }
    exits: []
  exit: { description: 外, items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).expect("新旧混在の items が parse できる");
    assert!(sc.validate().is_empty());
    let mut s = sc.initial_state(1);

    // fixed: 取得不可。理由は「備え付け・その場で使える」を説明する。
    let v = adjudicate(&s, &sc, &d(vec![StateOp::AddItem { item: "shower".into() }]));
    match v {
        Verdict::Reject { reasons } => {
            assert!(
                reasons.iter().any(|r| matches!(
                    r,
                    RejectReason::ItemFixed { item } if item == "shower"
                )),
                "備え付けは ItemFixed で却下"
            );
            let msg = reasons[0].localize(crate::Lang::Ja);
            assert!(msg.contains("備え付け"), "却下理由が備え付けを説明する: {msg}");
            assert!(msg.contains("使える"), "取らずに使えることを LLM に教える: {msg}");
        }
        Verdict::Accept => panic!("fixed アイテムの取得が通ってしまった"),
    }

    // infinite: 取る → 手放す → もう一度取れる (自販機)。
    apply(&mut s, &sc, &d(vec![StateOp::AddItem { item: "juice".into() }])).unwrap();
    apply(&mut s, &sc, &d(vec![StateOp::RemoveItem { item: "juice".into() }])).unwrap();
    apply(&mut s, &sc, &d(vec![StateOp::AddItem { item: "juice".into() }]))
        .expect("infinite は何度でも取れる");

    // once (旧形式 Gate 直書き = 既定): 取る → 手放す → 再取得は複製ゆえ却下。
    apply(&mut s, &sc, &d(vec![StateOp::AddItem { item: "rusty_key".into() }])).unwrap();
    apply(&mut s, &sc, &d(vec![StateOp::RemoveItem { item: "rusty_key".into() }])).unwrap();
    let v = adjudicate(&s, &sc, &d(vec![StateOp::AddItem { item: "rusty_key".into() }]));
    match v {
        Verdict::Reject { reasons } => assert!(
            reasons.iter().any(|r| matches!(
                r,
                RejectReason::ItemAlreadyTaken { item } if item == "rusty_key"
            )),
            "once の再取得 (複製) は ItemAlreadyTaken で却下"
        ),
        Verdict::Accept => panic!("once アイテムの複製が通ってしまった"),
    }
}

/// 【使えるフラグ / authored 専権フラグの機械判別】trigger effects・challenge 帰結
/// (on_success/on_failure/tier) が書くフラグは authored 専権 — LLM が set_flag すべきで
/// ない (却下ループの素)。`authored_only_flags` が宣言走査で収集し、`usable_flags`
/// (= allowed − 専権) が LLM への語彙提示 (prompt / FlagNotAllowed 却下文面) の素になる。
/// filter_authored_only_ops (op の構造的遮断) のフラグ版。
#[test]
fn authored_only_flags_are_excluded_from_usable_vocabulary() {
    let yaml = r#"
title: t
start: room
allowed_flags: [聞いた_在処, 罠が作動, 扉が開いた, 腕が滑った, 奇跡が起きた]
flag_titles: { 聞いた_在処: 鍵の在処の知識 }
triggers:
  - id: trap
    when: { kind: flag_is, key: 聞いた_在処, value: true }
    effects:
      - { op: set_flag, key: 罠が作動, value: true }
challenges:
  force:
    sides: 6
    dc: 4
    on_success: { flag: 扉が開いた }
    on_failure: { flag: 腕が滑った }
    tiers:
      crit: { natural: max, flag: 奇跡が起きた }
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty());
    let authored = sc.authored_only_flags();
    for f in ["罠が作動", "扉が開いた", "腕が滑った", "奇跡が起きた"] {
        assert!(authored.contains(f), "authored 専権に {f} が入る");
    }
    assert!(!authored.contains("聞いた_在処"), "LLM が立てる知識フラグは専権でない");
    let usable = sc.usable_flags();
    assert_eq!(usable.len(), 1);
    assert!(usable.contains("聞いた_在処"), "usable = allowed − authored 専権");

    // 幻フラグの却下理由が「使えるフラグ」語彙を運ぶ (self-repair が一発で直せる)。
    let s = sc.initial_state(1);
    match adjudicate(&s, &sc, &d(vec![StateOp::SetFlag { key: "幻".into(), value: true }])) {
        Verdict::Reject { reasons } => {
            let msg = reasons[0].localize(crate::Lang::Ja);
            assert!(msg.contains("聞いた_在処"), "使えるフラグを却下文面で提示: {msg}");
            assert!(!msg.contains("罠が作動"), "authored 専権は提示しない: {msg}");
        }
        Verdict::Accept => panic!("幻フラグは却下されるべき"),
    }
}

/// 【#51: challenge の effects 内 set_flag も専権 (2026-07-14 ユーザー報告)】
/// `authored_only_flags` の走査が challenge 帰結の `.flag` 欄しか見ておらず、
/// **`on_success`/`on_failure`/`tiers` の `effects` に書いた `set_flag` が漏れていた** —
/// そのフラグは GM の usable 語彙に出て (先取りを誘う)、#50 の engine バックストップも
/// 素通りする (二層とも開く)。effects は 2026-07-03 に足した「フラグ+トリガーの 2 点セット
/// 無しで直接動かす」経路で、そちらで書いた作者だけが穴に落ちる非対称だった。
#[test]
fn challenge_effects_setflags_are_authored_only() {
    let yaml = r#"
title: t
start: room
allowed_flags: [今日は働いた, 大失態を演じた, 挨拶した]
challenges:
  work:
    sides: 6
    dc: 4
    on_success: { effects: [{ op: set_flag, key: 今日は働いた, value: true }] }
    on_failure: { effects: [{ op: set_flag, key: 今日は働いた, value: true }] }
    tiers:
      fumble: { natural: min, effects: [{ op: set_flag, key: 大失態を演じた, value: true }] }
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(sc.validate().is_empty(), "{:?}", sc.validate());
    let authored = sc.authored_only_flags();
    assert!(authored.contains("今日は働いた"), "outcome.effects の set_flag も専権");
    assert!(authored.contains("大失態を演じた"), "tier.effects の set_flag も専権");
    let usable = sc.usable_flags();
    assert_eq!(usable.len(), 1, "usable に漏れない: {usable:?}");
    assert!(usable.contains("挨拶した"));

    // #50 のバックストップも effects 経路のフラグに効く (見せない + 通さないの二層)。
    let s = sc.initial_state(1);
    let preempt = d(vec![StateOp::SetFlag { key: "今日は働いた".into(), value: true }]);
    match adjudicate(&s, &sc, &preempt) {
        Verdict::Reject { reasons } => assert!(
            reasons.iter().any(|r| matches!(r, RejectReason::FlagAuthoredOnly { key, .. } if key == "今日は働いた")),
            "effects 経路の専権フラグへの LLM set_flag を却下: {reasons:?}"
        ),
        Verdict::Accept => panic!("effects 経路の専権フラグは却下されるべき (#51)"),
    }
}

/// 【フラグの真化ターン記録】op / トリガー効果のどちらで立っても、`flag_turns` に
/// 「true になったターン」が刻まれる (apply 末尾の差分で一括捕捉)。提示層が chronicle の
/// 該当ターン要約と join して「何をして立ったフラグか」を思い出せる素。
#[test]
fn flag_turns_record_when_flags_became_true() {
    let yaml = r#"
title: t
start: room
allowed_flags: [x_flag, y_flag, z_flag]
triggers:
  - id: chain
    when: { kind: flag_is, key: y_flag, value: true }
    effects:
      - { op: set_flag, key: z_flag, value: true }
locations:
  room: { description: d, items: {}, exits: [] }
goal: { kind: always }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let mut s = sc.initial_state(1);
    apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "x_flag".into(), value: true }])).unwrap();
    apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "y_flag".into(), value: true }])).unwrap();
    assert_eq!(s.flag_turns.get("x_flag"), Some(&1), "op で立った x はターン 1");
    assert_eq!(s.flag_turns.get("y_flag"), Some(&2), "op で立った y はターン 2");
    assert_eq!(s.flag_turns.get("z_flag"), Some(&2), "トリガー効果で立った z も同ターンに記録");
}

/// 【知識フラグヒントの閉世界 / spec 03】flag_hints のキーが allowed_flags 未宣言なら
/// validate が弾く (幻フラグへのヒントを load 時に弾く。値は自由文の語り素材)。
#[test]
fn validate_rejects_undeclared_flag_hint() {
    let yaml = r#"
title: t
start: room
allowed_flags: [known]
flag_hints: { ghost: 賢者から聞いたら立てる }
goal: { kind: always }
locations:
  room: { description: d, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert!(
        sc.validate().iter().any(|e| matches!(e,
            crate::spine::ScenarioError::FlagHintUndeclared { flag } if flag == "ghost")),
        "未宣言フラグへのヒントを validate が弾く: {:?}", sc.validate()
    );
}

/// 【二重所有の罠 / flag_hint × 専権フラグ】「GM に立てさせたい」意図の flag_hint を、
/// トリガー/challenge の effects が書く**専権フラグ**に付けると、そのフラグは GM の usable
/// 一覧に一切出ずヒントが死ぬ (作者が踏みやすい罠)。**lint (警告・非 fatal)** — プレイは
/// 壊れないので validate (load 拒否) にはしない。fatal にすると配布済み content が受領側で
/// 死ぬ (実測: 書庫アップロード済みシナリオの大半が該当、2026-07-12 ユーザー報告)。
#[test]
fn flag_hint_on_authored_only_is_lint_not_fatal() {
    // 午後 はトリガー effects が set_flag する = 専権。そこに flag_hint を付けると死ぬ。
    let yaml = r#"
title: t
start: room
allowed_flags: [仕事完了, 午後]
flag_hints:
  仕事完了: 仕事を終えたら立てる
  午後: 午後になったら立てる
triggers:
  - id: 時間経過
    when: { kind: flag_is, key: 仕事完了, value: true }
    effects:
      - { op: set_flag, key: 午後, value: true }
goal: { kind: always }
locations:
  room: { description: d, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    // validate は通る (fatal にしない = 既存の配布済み content を殺さない)。
    assert!(sc.validate().is_empty(), "死んだヒントで load を拒否しない: {:?}", sc.validate());
    // lints が警告として名指しする。
    let warns = sc.lints();
    assert!(
        warns.iter().any(|e| matches!(e,
            crate::spine::ScenarioError::FlagHintOnAuthoredOnly { flag } if flag == "午後")),
        "専権フラグへのヒントを lint が報せる: {warns:?}"
    );
    // 仕事完了 は純粋 set_flag (GM が立てる) なのでヒントは生きる → lint にも出ない。
    assert!(
        !warns.iter().any(|e| matches!(e,
            crate::spine::ScenarioError::FlagHintOnAuthoredOnly { flag } if flag == "仕事完了")),
        "GM が立てるフラグへのヒントは健全: {warns:?}"
    );
}
