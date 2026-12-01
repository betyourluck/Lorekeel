//! 適用 — `apply` と op の原子適用・トリガーの連鎖発火・投票の集計。

use super::*;
use super::contest::stat_or_expr;
use super::decision::{decision_has_options, pending_check};

/// spec 39 (data_contract `Presence.on_arrival`): `to` へ移動したら、着いたときにその場に居る人物。
///
/// state の写しへ `{op: move, to}` だけのデルタを [`apply`] し、写しの `present_at` を返す — 到着時の
/// トリガー (同行・登場・退場)・来訪者の破棄・配置を**本物の適用と同じ経路**で通す (`Location.present`
/// を読むだけでは、到着時のトリガーで同行する人物を拾えない)。移動が却下されるなら None。
/// 写しで閉じるので、正本・RNG・発火済み・ターンは動かない。
pub fn present_on_arrival(
    state: &GameState,
    scenario: &Scenario,
    to: &str,
) -> Option<BTreeSet<crate::state::EntityId>> {
    let mut trial = state.clone();
    let delta = StateDelta::new("", vec![StateOp::Move { to: to.to_string() }]);
    apply(&mut trial, scenario, &delta).ok()?;
    Some(scenario.present_at(&trial))
}

/// `adjudicate` が `Accept` の時のみデルタを**原子的に**適用する。
///
/// `Reject` の場合 `state` は一切変更されず、`Err(Verdict::Reject)` を返す。
/// 含まれる [`StateOp::RequestRoll`] はここで決定論的に振られる。適用後、発火条件が
/// 真化したトリガー (Phase C) を連鎖発火させ、その出目と発火ビートも [`ApplyOutcome`] に含める。
pub fn apply(
    state: &mut GameState,
    scenario: &Scenario,
    delta: &StateDelta,
) -> Result<ApplyOutcome, Verdict> {
    // まず純粋関数で全検証 — ここを通ってから初めて state に触れる (原子性の担保)。
    match adjudicate(state, scenario, delta) {
        rejected @ Verdict::Reject { .. } => return Err(rejected),
        Verdict::Accept => {}
    }

    // フラグの真化点を刻むため、適用前の true 集合を控える (差分は apply 末尾で一括)。
    let flags_before: BTreeSet<String> =
        state.flags.iter().filter(|(_, v)| **v).map(|(k, _)| k.clone()).collect();

    let mut rolls = Vec::new();
    let mut checks = Vec::new();
    let mut stat_rolls = Vec::new();
    // spec 21: 確定行動 (resolution: none) の結末文。トリガー発火より**前**に起きた出来事なので
    // fired の先頭に置く (提示・還流とも既存のビート経路に相乗りする)。
    let mut certain_beats = Vec::new();
    apply_ops(state, scenario, delta, &mut rolls, &mut checks, &mut stat_rolls, &mut certain_beats);
    state.turn += 1;
    // 反応ビート (禁忌の双対)。受理・適用済みの実 state に対して発火判定する。
    let mut fired = fire_triggers(state, scenario, &mut rolls, &mut checks, &mut stat_rolls);
    if !certain_beats.is_empty() {
        certain_beats.append(&mut fired);
        fired = certain_beats;
    }

    // このターンに true へ真化したフラグへ「立ったターン」を刻む。差分方式なので
    // op / トリガー効果 / challenge 帰結のどの経路で立っても漏れなく捕捉される。
    let newly_true: Vec<String> = state
        .flags
        .iter()
        .filter(|(k, v)| **v && !flags_before.contains(*k))
        .map(|(k, _)| k.clone())
        .collect();
    for key in newly_true {
        state.flag_turns.insert(key, state.turn);
    }

    Ok(ApplyOutcome { rolls, checks, stat_rolls, fired })
}

/// 受理・適用後の `state` に対し、発火条件 `when` が真でまだ発火していないトリガーを発火させる。
///
/// 禁忌 (`check_taboos`) の双対: 禁忌が「真化を却下」するのに対し、トリガーは「真化で発火」する。
/// 発火は authored な `effects` を **検証せず** 原子適用し (シナリオ作者の信頼済データ、LLM 提案でない)、
/// 非 repeatable は [`GameState::fired`] に latch して二度目の発火を抑止する (edge-triggered once)。
/// 効果が別トリガーの `when` を真化させる連鎖は、新たな発火が無くなるまで settle する。authored 順で決定論。
///
/// **停止性 (二層管理)**: `fired_this_settle` (この apply 内の局所集合) に毎発火 id を入れ、
/// 同じトリガーは settle 内で二度選ばない → 1 回の apply で発火は高々 (トリガー数) 回 = **必ず停止**
/// (repeatable で効果が `when` を真のまま残しても無限ループしない)。永続 latch (`state.fired`) は
/// **非 repeatable のみ**に入れる。よって repeatable は次ターン以降 (新しい settle) で `when` 再真化時に再発火する。
pub(super) fn fire_triggers(
    state: &mut GameState,
    scenario: &Scenario,
    rolls: &mut Vec<RollOutcome>,
    checks: &mut Vec<CheckOutcome>,
    stat_rolls: &mut Vec<StatRollOutcome>,
) -> Vec<FiredTrigger> {
    let mut fired = Vec::new();
    // この apply (settle) 内で発火済みの id。repeatable も含め settle 内は高々 1 回 → 停止保証。
    let mut fired_this_settle: BTreeSet<TriggerId> = BTreeSet::new();
    loop {
        // この settle で未発火・永続 latch されておらず・発火条件成立の最初のトリガー (authored 順)。
        let next = scenario.triggers.iter().find(|t| {
            !fired_this_settle.contains(&t.id) && !state.fired.contains(&t.id) && t.when.eval(state, scenario)
        });
        let Some(t) = next else { break };

        // 効果は authored・信頼済なので validate せず原子適用する。
        // spec 21: 効果の中に確定行動があれば、その結末文もこの settle のビート列へ合流する。
        let effect_delta = StateDelta::new(String::new(), t.effects.clone());
        let mut certain_beats = Vec::new();
        apply_ops(state, scenario, &effect_delta, rolls, checks, stat_rolls, &mut certain_beats);
        fired.append(&mut certain_beats);

        fired_this_settle.insert(t.id.clone());
        if !t.repeatable {
            state.fired.insert(t.id.clone()); // 非 repeatable のみ永続 latch (once)。
        }
        fired.push(FiredTrigger {
            id: t.id.clone(),
            narration: t.narration.clone(),
            recall: t.recall.clone(), // cue を passthrough。解釈は harness。
            image: t.image.clone(),   // イベント CG を passthrough。解決は提示層。
            image_mode: t.image_mode,
            image_hold: t.image_hold, // 保持の解釈は提示層 (engine は運ぶだけ)。
            sound: t.sound.clone(),   // SE を passthrough。再生は提示層。
        });
    }
    fired
}

/// **決定論 op** を state に適用する (検証なし・ダイス無し)。
///
/// `apply_ops` (実適用) と `validate_ops` の逐次射影 (spec 09) が**共有**する —
/// 射影と実適用の乖離を構造的に防ぐ (二重実装は将来の齟齬源)。
/// 戻り値: この関数が処理した (決定論 op だった) か。ダイス op と authored 専権 op は false。
pub(super) fn apply_deterministic_op(state: &mut GameState, scenario: &Scenario, op: &StateOp) -> bool {
    match op {
        StateOp::AddItem { item } => {
            // 既に所持しているなら no-op (spec 09-B。taken の記録もしない)。
            if !state.has_item(PLAYER, item) {
                state.add_to_inventory(PLAYER, item);
                // once アイテムは「持ち去った」事実を**その時点の現在地**に記録
                // (再取得=複製の遮断)。Move を含む delta では逐次の現在地が基準
                // (spec 09: 裁定も適用も同じ順次意味論)。
                let here = state.location.clone();
                if scenario
                    .locations
                    .get(&here)
                    .and_then(|l| l.items.get(item))
                    .map(|li| li.take())
                    == Some(TakeMode::Once)
                {
                    state.record_taken(&here, item);
                }
            }
            true
        }
        StateOp::RemoveItem { item } => {
            state.remove_from_inventory(PLAYER, item);
            true
        }
        StateOp::GiveItem { from, to, item } => {
            // adjudicate が from 所持・to 既知を保証済。原子的に移す。
            state.remove_from_inventory(from, item);
            state.add_to_inventory(to, item);
            true
        }
        StateOp::SetFlag { key, value } => {
            state.flags.insert(key.clone(), *value);
            true
        }
        StateOp::Move { to } => {
            state.location = to.clone();
            // 揮発 presence (来訪者) は**立てた場所を離れた瞬間に破棄**する — 実効 presence は
            // `Location.present` の土台へ戻る (2026-07-25)。永続 (同行者) は場所を持たないので残る。
            // ここは `validate_ops` の逐次射影と実適用が共有するので、裁定のドライランと実行が
            // 構造的に一致する (spec 09)。
            // (MSRV 1.80 ゆえ `is_none_or` は使えない — `map_or` で書く)
            state.present_overrides.retain(|_, ov| ov.at().map_or(true, |at| at == to));
            true
        }
        // --- 算術はエンジンが行う。LLM は意図だけ提案、値は持てない ---
        StateOp::AdjustStat { entity, key, delta } => {
            let next = state.stat_of(entity, key) + delta; // 加減
            let clamped = clamp_stat(scenario, entity, key, next);
            state.set_stat(entity, key, clamped);
            true
        }
        StateOp::ScaleStat { entity, key, num, den } => {
            // den != 0 は adjudicate が保証済。乗算先行で精度を確保。
            let next = state.stat_of(entity, key).saturating_mul(*num) / den;
            let clamped = clamp_stat(scenario, entity, key, next);
            state.set_stat(entity, key, clamped);
            true
        }
        StateOp::CastVote { voter, target } => {
            // 一人一票 (voter キーの map)。再投票は上書き。
            state.votes.insert(voter.clone(), target.clone());
            true
        }
        _ => false,
    }
}

/// delta の各 op を state に適用する (検証なし)。`apply` と taboo 射影が共有する。
/// [`StateOp::RequestRoll`]/[`StateOp::Check`] はここで決定論的に振られ、`rolls`/`checks` に積まれる。
/// 決定論 op は [`apply_deterministic_op`] へ委譲 (裁定の射影と同一コード)。
pub(super) fn apply_ops(
    state: &mut GameState,
    scenario: &Scenario,
    delta: &StateDelta,
    rolls: &mut Vec<RollOutcome>,
    checks: &mut Vec<CheckOutcome>,
    stat_rolls: &mut Vec<StatRollOutcome>,
    // spec 21: 確定行動 (resolution: none) の結末文を発火ビートとして載せる出口。
    beats: &mut Vec<FiredTrigger>,
) {
    for op in &delta.ops {
        if apply_deterministic_op(state, scenario, op) {
            continue;
        }
        match op {
            StateOp::RequestRoll { sides, dc } => {
                let result = state.rng.roll(*sides);
                rolls.push(RollOutcome {
                    sides: *sides,
                    dc: *dc,
                    result,
                    success: result >= *dc,
                });
            }
            StateOp::Check { entity, stat, sides, dc } => {
                // 技能判定: 1d{sides} + stat修正 vs dc。出目も合計もエンジンが決める。
                let roll = state.rng.roll(*sides);
                let modifier = state.stat_of(entity, stat);
                let total = roll as i64 + modifier;
                checks.push(CheckOutcome {
                    entity: entity.clone(),
                    stat: stat.clone(),
                    sides: *sides,
                    count: 1,
                    times: 1,
                    roll,
                    modifier,
                    total,
                    dc: *dc,
                    success: total >= *dc as i64,
                    tier: None, // 素の判定は極を持たない (tier は authored challenge の専権)。
                    narration: String::new(), // 素の Check は authored 結末文を持たない (LLM が次ターンに語る)。
                    sound: String::new(),     // 素の Check は authored 効果音を持たない。
                    degree: None,             // 加算式は成功度を持たない (spec 16)。
                    pushed: false,
                    spent: 0,
                    pending: false,
                });
            }
            StateOp::CheckUnder { entity, key } => {
                // d100 ロールアンダー即興判定 (spec 16)。目標値 = stat 現在値。
                // 出目も成功度もエンジンが決める (LLM は主張できない)。帰結は持たない。
                let roll = state.rng.roll(100);
                let target = state.stat_of(entity, key);
                let (degree, success) = percentile_degree(roll, target);
                checks.push(CheckOutcome {
                    entity: entity.clone(),
                    stat: key.clone(),
                    sides: 100,
                    count: 1,
                    times: 1,
                    roll,
                    modifier: 0,
                    total: i64::from(roll),
                    // dc = 実効目標値 (表示用)。負の stat は 0 に写す (u32 表示の安全側)。
                    dc: target.clamp(0, i64::from(u32::MAX)) as u32,
                    success,
                    tier: None,
                    narration: String::new(),
                    sound: String::new(),
                    degree: Some(degree.to_string()),
                    pushed: false,
                    spent: 0,
                    pending: false,
                });
            }
            StateOp::RollStat { entity, key, count, sides, bonus, negate } => {
                // 可変量ダイス (spec 16)。ここに到達するのは authored effects のみ
                // (LLM 提案は adjudicate が StatRollNotAllowed で却下済)。
                let die_rolls: Vec<u32> = (0..*count).map(|_| state.rng.roll(*sides)).collect();
                let sum: i64 = die_rolls.iter().map(|r| i64::from(*r)).sum::<i64>() + bonus;
                let amount = if *negate { -sum } else { sum };
                let next = state.stat_of(entity, key) + amount;
                let clamped = clamp_stat(scenario, entity, key, next);
                state.set_stat(entity, key, clamped);
                stat_rolls.push(StatRollOutcome {
                    entity: entity.clone(),
                    key: key.clone(),
                    count: *count,
                    sides: *sides,
                    bonus: *bonus,
                    rolls: die_rolls,
                    amount,
                });
            }
            StateOp::AttemptChallenge { entity, challenge } => {
                // adjudicate が challenge 既知・stat 宣言済を保証済。authored 定義から判定を組む。
                // ここに到達する challenge は必ず存在する (adjudicate 通過後)。
                if let Some(def) = scenario.challenge(challenge) {
                    // spec 21 確定行動: 振らずに on_success を適用する。**RNG を消費しない**
                    // (確定行動の有無でダイス列が変わらない = 決定論)。CheckOutcome も積まない
                    // — 判定していないものを判定に見せない (🎯 行・伏せカードを出さない)。
                    // 結末文は発火ビート経路で提示する (authored narration を捨てない)。
                    if def.resolution == crate::spine::Resolution::None {
                        if let Some(outcome) = &def.on_success {
                            if let Some(flag) = &outcome.flag {
                                state.flags.insert(flag.clone(), true);
                            }
                            if !outcome.effects.is_empty() {
                                let effect_delta =
                                    StateDelta::new(String::new(), outcome.effects.clone());
                                apply_ops(state, scenario, &effect_delta, rolls, checks, stat_rolls, beats);
                            }
                            if !outcome.narration.trim().is_empty() {
                                beats.push(FiredTrigger {
                                    id: challenge.clone(),
                                    narration: outcome.narration.clone(),
                                    recall: None,
                                    image: None,
                                    image_mode: None,
                                    image_hold: None,
                                    sound: (!outcome.sound.is_empty())
                                        .then(|| outcome.sound.clone()),
                                });
                            }
                        }
                        continue;
                    }
                    if def.resolution == crate::spine::Resolution::Percentile {
                        // d100 ロールアンダー (spec 16)。目標値 = 判定主体の stat + modifiers
                        // (percentile では bonus を目標値に加算 = 「技能値 +10 相当」)。
                        let roll = state.rng.roll(100);
                        let subject = def.entity.as_ref().unwrap_or(entity);
                        // 目標値の素: stat 現在値 or 式修正 (spec 19。式は現在値で評価)。
                        let base = stat_or_expr(state, subject, &def.stat, &def.expr);
                        let cond_mod: i64 =
                            def.modifiers.iter().filter(|m| m.when.eval(state, scenario)).map(|m| m.bonus).sum();
                        let target = base + cond_mod;
                        let (degree, success) = percentile_degree(roll, target);
                        // spec 18 Phase B: 決断つき challenge の通常失敗は帰結を適用せず凍結する
                        // (apply 済みの帰結は巻き戻せない → プッシュ/差分買いの確定まで遅延)。
                        // fumble は final (逃れられない)、player 以外の主体は凍結しない。
                        if degree == "failure" && subject == PLAYER {
                            let p = crate::state::PendingDecision {
                                challenge: challenge.clone(),
                                entity: subject.clone(),
                                stat: def.stat.clone().unwrap_or_default(),
                                sides: 100,
                                count: 1,
                                times: 1,
                                roll,
                                modifier: cond_mod,
                                total: i64::from(roll),
                                dc: target.clamp(0, i64::from(u32::MAX)) as u32,
                                degree: Some(degree.to_string()),
                                pushed: false,
                            };
                            if decision_has_options(state, scenario, def, &p) {
                                checks.push(pending_check(&p));
                                state.pending_decisions.push(p);
                                continue;
                            }
                        }
                        // 帰結スロット: degree 別 → フォールバック連鎖 (apply と射影が共有する
                        // resolve_degree_slot で解決)。フラグ直書き + effects 原子適用は additive と同型。
                        let outcome = resolve_degree_slot(def, degree);
                        if let Some(flag) = outcome.and_then(|o| o.flag.as_ref()) {
                            state.flags.insert(flag.clone(), true);
                        }
                        let effects: Vec<StateOp> =
                            outcome.map(|o| o.effects.clone()).unwrap_or_default();
                        if !effects.is_empty() {
                            let effect_delta = StateDelta::new(String::new(), effects);
                            apply_ops(state, scenario, &effect_delta, rolls, checks, stat_rolls, beats);
                        }
                        checks.push(CheckOutcome {
                            entity: subject.clone(),
                            stat: def.stat.clone().unwrap_or_default(),
                            sides: 100,
                            count: 1,
                            times: 1,
                            roll,
                            // percentile の modifier は「目標値への修正」(出目加算ではない)。
                            modifier: cond_mod,
                            total: i64::from(roll),
                            dc: target.clamp(0, i64::from(u32::MAX)) as u32,
                            success,
                            tier: None,
                            narration: outcome.map(|o| o.narration.clone()).unwrap_or_default(),
                            sound: outcome.map(|o| o.sound.clone()).unwrap_or_default(),
                            degree: Some(degree.to_string()),
                            pushed: false,
                            spent: 0,
                            pending: false,
                        });
                        continue;
                    }
                    // 素の合計: count 個の d{sides} (既定 1 = 従来形)。tier は素の合計で判定し、
                    // times (乗数) は**合計だけ**に掛かる (修正は乗算の後 — 3D6×5 系)。
                    let count = def.count.max(1);
                    let roll: u32 = (0..count).map(|_| state.rng.roll(def.sides)).sum();
                    // 判定主体: authored 固定 (def.entity) が op の entity を上書きする。
                    let subject = def.entity.as_ref().unwrap_or(entity);
                    // stat 無し = 能力に依らない純粋ダイス (修正値 0)。式修正 (spec 19) があれば
                    // 現在値で評価した値が修正になる ((CON+SIZ)/2 等)。
                    let stat_mod = stat_or_expr(state, subject, &def.stat, &def.expr);
                    // 条件付き修正: when (Gate) が真の分だけ bonus を加える (導師の教えで +5 等)。
                    let cond_mod: i64 = def.modifiers.iter().filter(|m| m.when.eval(state, scenario)).map(|m| m.bonus).sum();
                    let modifier = stat_mod + cond_mod;
                    let total = i64::from(roll) * def.times.max(1) + modifier;
                    let success = total >= def.dc as i64;
                    // 極 (tier): 自然出目が min/max/閾値に該当する authored tier を引く。
                    // 複数該当時は BTreeMap のキー名昇順で最初が勝つ (決定論)。
                    // 該当 tier に flag があれば engine が直書きする (通常成否フラグと併存)。
                    // 閾値欠落 (validate が弾く前提だが) は発火させない安全側 (map_or false)。
                    // 凍結判定 (spec 18) に tier 該当の有無が要るため、成否帰結より先に引く。
                    let hit = def.tiers.iter().find(|(_, t)| match t.natural {
                        // 素の合計で判定: min = 全部 1 (合計 == count) / max = 全部最大。
                        crate::spine::Natural::Min => roll == count,
                        crate::spine::Natural::Max => roll == def.sides * count,
                        crate::spine::Natural::AtMost => t.threshold.is_some_and(|n| roll <= n),
                        crate::spine::Natural::AtLeast => t.threshold.is_some_and(|n| roll >= n),
                    });
                    // spec 18 Phase B: 決断つき challenge の**素の失敗**は帰結を凍結する。
                    // tier 該当 (大失敗等) は authored の劇 = final なので凍結しない
                    // (additive の fumble 相当)。player 以外の主体も凍結しない。
                    if !success && hit.is_none() && subject == PLAYER {
                        let p = crate::state::PendingDecision {
                            challenge: challenge.clone(),
                            entity: subject.clone(),
                            stat: def.stat.clone().unwrap_or_default(),
                            sides: def.sides,
                            count: def.count.max(1),
                            times: def.times.max(1),
                            roll,
                            modifier,
                            total,
                            dc: def.dc,
                            degree: None,
                            pushed: false,
                        };
                        if decision_has_options(state, scenario, def, &p) {
                            checks.push(pending_check(&p));
                            state.pending_decisions.push(p);
                            continue;
                        }
                    }
                    // 通常成否の帰結 (フラグ + 結末ナレーション)。フラグは直書き (validate が宣言保証)。
                    let outcome = if success { def.on_success.as_ref() } else { def.on_failure.as_ref() };
                    if let Some(flag) = outcome.and_then(|o| o.flag.as_ref()) {
                        state.flags.insert(flag.clone(), true);
                    }
                    let tier = hit.map(|(name, _)| name.clone());
                    if let Some((_, t)) = hit {
                        if let Some(flag) = &t.flag {
                            state.flags.insert(flag.clone(), true);
                        }
                    }
                    // 帰結の直接効果 (authored 専権 — trigger effects と同じ信頼モデルで
                    // apply_ops 直行)。通常成否と極の effects は併存で、同一 apply 内に
                    // 原子適用される (attempt_challenge の入れ子は validate が遮断済)。
                    let mut effects: Vec<StateOp> =
                        outcome.map(|o| o.effects.clone()).unwrap_or_default();
                    if let Some((_, t)) = hit {
                        effects.extend(t.effects.iter().cloned());
                    }
                    if !effects.is_empty() {
                        let effect_delta = StateDelta::new(String::new(), effects);
                        apply_ops(state, scenario, &effect_delta, rolls, checks, stat_rolls, beats);
                    }
                    // 結末ナレーション: 極(tier)に narration があれば優先 (より具体的・劇的)、
                    // 無ければ通常成否の narration。毎回・同ターンに提示層が出す (非 latch)。
                    let narration = hit
                        .map(|(_, t)| t.narration.clone())
                        .filter(|n| !n.is_empty())
                        .or_else(|| outcome.map(|o| o.narration.clone()))
                        .unwrap_or_default();
                    // 結末効果音: narration と同じ優先順 (tier 優先 → 通常成否)。提示層が
                    // audios/ から解決し one-shot 再生する。
                    let sound = hit
                        .map(|(_, t)| t.sound.clone())
                        .filter(|s| !s.is_empty())
                        .or_else(|| outcome.map(|o| o.sound.clone()))
                        .unwrap_or_default();
                    checks.push(CheckOutcome {
                        // 提示は実際に振った主体 (authored 固定があればそれ) — UI/還流が正しい名を出す。
                        entity: subject.clone(),
                        stat: def.stat.clone().unwrap_or_default(),
                        sides: def.sides,
                        count: def.count.max(1),
                        times: def.times.max(1),
                        roll,
                        modifier,
                        total,
                        dc: def.dc,
                        success,
                        tier,
                        narration,
                        sound,
                        degree: None, // 加算式は成功度を持たない (spec 16)。
                        pushed: false,
                        spent: 0,
                        pending: false,
                    });
                }
            }
            StateOp::AttemptContest { contest } => {
                // 対決を開く (spec 18 Phase C)。この apply ではダイスを振らない —
                // ラウンドは決着まで contest_round がプレイヤーと直接回す (LLM 非関与)。
                state.pending_contest = Some(crate::state::PendingContest {
                    contest: contest.clone(),
                    rounds: 0,
                    wins: 0,
                    losses: 0,
                    ties: 0,
                });
            }
            StateOp::GrantSkill { entity, skill } => {
                // ここに到達するのは authored トリガーの effect のみ (LLM 提案は adjudicate で却下済)。
                state.grant_skill(entity, skill);
            }
            StateOp::RecordTurn { entity, key } => {
                // ここに到達するのは authored トリガーの effect のみ (LLM 提案は adjudicate で却下済)。
                // 現在ターンを生値で刻む (stat 境界で clamp しない = タイムスタンプ)。
                let t = i64::from(state.turn);
                state.set_stat(entity, key, t);
            }
            StateOp::SetAttribute { entity, key, value } => {
                // ここに到達するのは authored トリガーの effect のみ (LLM 提案は adjudicate で却下済)。
                state.set_attribute(entity, key, value);
            }
            StateOp::SetPresence { entity, present, volatile } => {
                // ここに到達するのは authored トリガーの effect のみ (LLM 提案は adjudicate で却下済)。
                // 揮発は**適用時の現在地**に紐づけ、そこを離れた時点で破棄する (来訪者)。
                let ov = if *volatile {
                    crate::state::PresenceOverride::Volatile {
                        present: *present,
                        at: state.location.clone(),
                    }
                } else {
                    crate::state::PresenceOverride::Persistent(*present)
                };
                state.present_overrides.insert(entity.clone(), ov);
            }
            StateOp::MoveCharacter { entity, to } => {
                // ここに到達するのは authored 効果のみ (LLM 提案は adjudicate で却下済)。
                // キャラの居場所を置く — 主人公の move で破棄されない (at() が None) ので残り続ける。
                state
                    .present_overrides
                    .insert(entity.clone(), crate::state::PresenceOverride::Placed { at: to.clone() });
            }
            StateOp::ResolveVote => {
                // ここに到達するのは authored トリガーの effect のみ (LLM 提案は adjudicate で却下済)。
                // 開票 → 死亡 → カウンタ再計算 → 票リセット、を一箇所で原子適用 (spec 06 Phase C)。
                resolve_vote(state, scenario);
            }
            // 決定論 op は apply_deterministic_op が処理済み (continue で到達しない)。
            _ => {}
        }
    }
}

/// "VOTE_RNG" (ASCII)。同数抽選の専用ストリームのラベル (role_rng と同系)。
const VOTE_RNG_LABEL: u64 = 0x564F_5445_5F52_4E47;

/// 開票の原子適用 (spec 06 Phase C)。票が無ければ何もしない。
///
/// 1. 集計 (BTreeMap = 決定論順) → 最多得票者。同数は **seed 派生の専用ストリーム**
///    (seed ^ VOTE_RNG ^ turn) で抽選 — 決定論・本流ダイス列非消費・ターンごとに変わる。
/// 2. 死亡: `生存`=0 (Gate/集計の**正本**) + `present_overrides`=false (表示への**投影**。
///    presence 接地が「死者の発言」を防ぐ砦になる)。
/// 3. `role_assignment` 盤面なら bookkeeping stat を再計算: `生存{役職}数` 減算・`生存者数`
///    減算・各役職の優位 stat `{役職}優位 = 2×生存{役職}数 − 生存者数` (パリティ勝利条件を
///    単体比較 Gate で書くための差分 stat)。
/// 4. 票をリセット (次のフェーズへ)。
fn resolve_vote(state: &mut GameState, scenario: &Scenario) {
    if state.votes.is_empty() {
        return;
    }
    // 集計。BTreeMap なので得票順・同数候補の並びが決定論。
    let mut tally: BTreeMap<&String, u32> = BTreeMap::new();
    for target in state.votes.values() {
        *tally.entry(target).or_insert(0) += 1;
    }
    let max = *tally.values().max().expect("votes 非空");
    let top: Vec<String> =
        tally.iter().filter(|(_, n)| **n == max).map(|(t, _)| (*t).clone()).collect();
    let victim = if top.len() == 1 {
        top[0].clone()
    } else {
        // 同数はエンジンが抽選 (決定論)。turn を混ぜるので同じ顔ぶれの同数でもターンが違えば
        // 結果が変わりうるが、同 seed 同経過なら必ず同じ。
        let mut vote_rng = RngState {
            seed: state.rng.seed ^ VOTE_RNG_LABEL ^ u64::from(state.turn),
            cursor: 0,
        };
        top[(vote_rng.roll(top.len() as u32) - 1) as usize].clone()
    };

    // 死亡の原子適用: 正本 (生存 stat) + 表示への投影 (presence)。
    state.set_stat(&victim, "生存", 0);
    // 死亡は**永続** — 処刑された者はどこにも現れない (揮発にすると場所を変えて蘇る)。
    state
        .present_overrides
        .insert(victim.clone(), crate::state::PresenceOverride::Persistent(false));

    // 役職カウンタ・優位 stat の再計算 (role_assignment 盤面のみ)。
    if let Some(ra) = &scenario.role_assignment {
        if let Some(role) = state.attributes.get(&victim).and_then(|a| a.get(&ra.key)).cloned() {
            let key = format!("生存{role}数");
            let n = state.stat_of(PLAYER, &key);
            state.set_stat(PLAYER, &key, n - 1);
        }
        let alive = state.stat_of(PLAYER, "生存者数") - 1;
        state.set_stat(PLAYER, "生存者数", alive);
        for role in ra.pool.keys() {
            let n = state.stat_of(PLAYER, &format!("生存{role}数"));
            state.set_stat(PLAYER, &format!("{role}優位"), 2 * n - alive);
        }
    }

    state.votes.clear();
}
