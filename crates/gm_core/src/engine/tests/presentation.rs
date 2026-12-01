//! 提示の素 — epilogue_prompt・場所の present と顔アイコン・トリガーの画像と音。

use super::*;

/// 【spec 11 Phase A】`GoalDef.epilogue_prompt` が parse され (省略時 None = 既存 YAML
/// 無改修)、「指示あり + 結末文なし」の goal だけを lint が警告する。空の定義は
/// `trim().is_empty()` — narration が空文字/空白のみでも「無い」、epilogue_prompt が
/// 空白のみなら「書いていない」扱いで沈黙 (フォールバック不能の組み合わせだけを名指し)。
#[test]
fn epilogue_prompt_parses_and_lint_requires_narration() {
    let yaml = r#"
title: t
start: room
goals:
  - { id: ok, when: { kind: always }, narration: 幕が下りた, epilogue_prompt: 生存者のその後を一人ずつ }
  - { id: bare, when: { kind: always }, epilogue_prompt: 余韻を語れ }
  - { id: blank_narr, when: { kind: always }, narration: "   ", epilogue_prompt: 余韻を語れ }
  - { id: blank_prompt, when: { kind: always }, epilogue_prompt: "   " }
  - { id: plain, when: { kind: always }, narration: 終わり }
locations:
  room: { description: d, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert_eq!(
        sc.goals[0].epilogue_prompt.as_deref(),
        Some("生存者のその後を一人ずつ"),
        "指示が parse される"
    );
    assert_eq!(sc.goals[4].epilogue_prompt, None, "省略時は None (既存 YAML 無改修)");
    assert!(sc.validate().is_empty(), "lint であって load 拒否ではない: {:?}", sc.validate());

    let lints = sc.lints();
    let warns: Vec<&str> = lints
        .iter()
        .filter_map(|e| match e {
            crate::spine::ScenarioError::EpilogueWithoutNarration { goal } => {
                Some(goal.as_str())
            }
            _ => None,
        })
        .collect();
    assert!(warns.contains(&"bare"), "結末文なし + 指示ありを警告: {warns:?}");
    assert!(warns.contains(&"blank_narr"), "空白のみの結末文も「無い」扱い: {warns:?}");
    assert!(!warns.contains(&"ok"), "結末文があれば沈黙");
    assert!(!warns.contains(&"blank_prompt"), "空白のみの指示は「書いていない」扱いで沈黙");
    assert!(!warns.contains(&"plain"), "指示なしは対象外");
}

/// 【アセット passthrough】Location.image/present・CharacterDef.icon が serde で読まれる
/// (engine は使わない不透明データ。提示層が背景/顔アイコン/presence に使う)。
#[test]
fn location_present_and_character_icon_parse() {
    let yaml = r#"
title: t
start: room
characters:
  moka: { name: モカ, icon: moka.svg, stats: { 好感度: { initial: 10, min: 0, max: 100 } } }
goal: { kind: always }
locations:
  room: { description: d, image: room.svg, bgm: shrine.ogg, present: [moka], items: {}, exits: [] }
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    assert_eq!(sc.characters["moka"].icon.as_deref(), Some("moka.svg"), "NPC の顔アイコン ID");
    let room = sc.location("room").unwrap();
    assert_eq!(room.image.as_deref(), Some("room.svg"), "場所の背景 ID");
    assert_eq!(room.bgm.as_deref(), Some("shrine.ogg"), "場所のループ BGM ID (Phase 3)");
    assert!(room.present.contains("moka"), "場所の presence");
}

/// 【イベント CG passthrough (Phase 2)】`Trigger.image`/`image_mode` が serde で読まれ、
/// 発火時に `FiredTrigger` へそのまま載る (engine は解釈しない不透明データ。解決は提示層)。
#[test]
fn trigger_image_passthrough_to_fired() {
    let yaml = r#"
title: t
start: room
allowed_flags: [done]
goal: { kind: flag_is, key: done, value: true }
locations:
  room: { description: d, exits: [] }
triggers:
  - id: cg_beat
    when: { kind: always }
    effects:
      - { op: set_flag, key: done, value: true }
    narration: 光が祭壇を満たす。
    image: awakening.svg
    image_mode: overlay
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let mut s = sc.initial_state(1);
    let out = apply(&mut s, &sc, &d(vec![])).expect("空デルタは合法");

    let beat = out.fired.iter().find(|f| f.id == "cg_beat").expect("発火する");
    assert_eq!(beat.image.as_deref(), Some("awakening.svg"), "イベント CG ID を passthrough");
    assert_eq!(beat.image_mode, Some(ImageMode::Overlay), "表示モードを passthrough");
}

/// 【イベント CG の保持 (2026-07-28)】`image_hold` が serde で読まれ `FiredTrigger` へ
/// passthrough される (engine は解釈しない — 保持は提示層の仕事)。省略は従来どおり None
/// (= そのターンだけ) で、既存 content の挙動は変わらない。
#[test]
fn trigger_image_hold_passthrough_and_defaults_to_none() {
    let yaml = r#"
title: t
start: room
allowed_flags: [出す, 消す]
goal: { kind: flag_is, key: 消す, value: true }
locations:
  room: { description: d, exits: [] }
triggers:
  - id: 告白
    when: { kind: flag_is, key: 出す, value: true }
    narration: 二人の影が重なる。
    image: 告白.webp
    image_hold: show
  - id: 幕
    when: { kind: flag_is, key: 消す, value: true }
    narration: 場面が戻る。
    image: 告白.webp
    image_hold: hide
  - id: 瞬間
    when: { kind: always }
    narration: 稲光。
    image: 雷.webp
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let mut s = sc.initial_state(1);

    let out = apply(&mut s, &sc, &d(vec![])).expect("空デルタは合法");
    let flash = out.fired.iter().find(|f| f.id == "瞬間").expect("発火");
    assert_eq!(flash.image_hold, None, "省略は従来どおり瞬間 (既存 content の挙動不変)");

    let out = apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "出す".into(), value: true }]))
        .expect("受理");
    let show = out.fired.iter().find(|f| f.id == "告白").expect("発火");
    assert_eq!(show.image_hold, Some(crate::ImageHold::Show), "show を passthrough");
    assert_eq!(show.image.as_deref(), Some("告白.webp"));

    let out = apply(&mut s, &sc, &d(vec![StateOp::SetFlag { key: "消す".into(), value: true }]))
        .expect("受理");
    let hide = out.fired.iter().find(|f| f.id == "幕").expect("発火");
    assert_eq!(hide.image_hold, Some(crate::ImageHold::Hide), "hide を passthrough");
}

/// 【既定モード】`image_mode` 省略時は `None` のまま (提示層が Background と解釈する)。
#[test]
fn trigger_image_mode_defaults_to_none() {
    let yaml = r#"
title: t
start: room
allowed_flags: [done]
goal: { kind: flag_is, key: done, value: true }
locations:
  room: { description: d, exits: [] }
triggers:
  - id: cg_beat
    when: { kind: always }
    effects:
      - { op: set_flag, key: done, value: true }
    image: scene.svg
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let mut s = sc.initial_state(1);
    let out = apply(&mut s, &sc, &d(vec![])).expect("空デルタは合法");

    let beat = out.fired.iter().find(|f| f.id == "cg_beat").expect("発火する");
    assert_eq!(beat.image.as_deref(), Some("scene.svg"));
    assert_eq!(beat.image_mode, None, "省略時は None (既定 Background は提示層の解釈)");
}

/// 【SE passthrough (Phase 3)】`Trigger.sound` が serde で読まれ、発火時に `FiredTrigger.sound`
/// へそのまま載る (engine は解釈しない不透明データ。再生は提示層)。省略時は `None`。
#[test]
fn trigger_sound_passthrough_to_fired() {
    let yaml = r#"
title: t
start: room
allowed_flags: [done, hit]
goal: { kind: flag_is, key: done, value: true }
locations:
  room: { description: d, exits: [] }
triggers:
  - id: se_beat
    when: { kind: always }
    effects:
      - { op: set_flag, key: hit, value: true }
    narration: 岩が砕ける。
    sound: rockfall.ogg
  - id: silent_beat
    when: { kind: flag_is, key: hit, value: true }
    effects:
      - { op: set_flag, key: done, value: true }
    narration: 静寂が戻る。
"#;
    let sc = Scenario::from_yaml(yaml).unwrap();
    let mut s = sc.initial_state(1);
    let out = apply(&mut s, &sc, &d(vec![])).expect("空デルタは合法");

    let se = out.fired.iter().find(|f| f.id == "se_beat").expect("発火する");
    assert_eq!(se.sound.as_deref(), Some("rockfall.ogg"), "SE ID を passthrough");
    let silent = out.fired.iter().find(|f| f.id == "silent_beat").expect("連鎖発火する");
    assert_eq!(silent.sound, None, "sound 省略時は None (SE 無し)");
}

/// 【却下時は不発】不正 op を含むデルタは却下され、trigger も発火しない (原子性)。
#[test]
fn rejected_delta_fires_no_trigger() {
    let sc = recall();
    let mut s = sc.initial_state(7);
    // 好感度 +30 (単体なら閾値を跨ぐ) と未宣言 stat の不正 op を束ねる。
    let delta = d(vec![
        StateOp::AdjustStat { entity: "alice".into(), key: "好感度".into(), delta: 30 },
        StateOp::AdjustStat { entity: "alice".into(), key: "mana".into(), delta: 1 }, // 未宣言で不正
    ]);
    assert!(apply(&mut s, &sc, &delta).is_err());
    assert_eq!(s.stat_of("alice", "好感度"), 0, "却下なら好感度も動かない");
    assert!(!s.flag("promise_remembered"), "却下されたデルタは trigger を発火させない");
    assert!(s.fired.is_empty());
    assert_eq!(s.turn, 0);
}
