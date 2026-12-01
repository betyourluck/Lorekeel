//! 決断つき判定 — プッシュ / 差分買い (spec 18 Phase B)。

use super::*;
use super::apply::{apply_ops, fire_triggers};

// =============================================================================
// 決断つき判定 — プッシュ / 差分買い (spec 18 Phase B)
//
// 第三の権能「プレイヤー op」: LLM 提案でも authored 専権でもなく、プレイヤーが UI から
// 直接 engine に入れる決断。凍結された失敗 (PendingDecision) を Accept / Push / Buy の
// いずれかで確定し、そこで初めて帰結 (フラグ/effects/トリガー) を原子適用する。
// LLM を介さない = トークンを消費しない。
// =============================================================================

/// 凍結中の判定の CheckOutcome (提示用)。narration/sound は決断確定まで空 —
/// 結末文が先に見えたら開帳の意味がない (spec 18 Phase A の伏せと同じ理由で B でも守る)。
pub(super) fn pending_check(p: &crate::state::PendingDecision) -> CheckOutcome {
    CheckOutcome {
        entity: p.entity.clone(),
        stat: p.stat.clone(),
        sides: p.sides,
        count: p.count.max(1),
        times: p.times.max(1),
        roll: p.roll,
        modifier: p.modifier,
        total: p.total,
        dc: p.dc,
        success: false,
        tier: None,
        narration: String::new(),
        sound: String::new(),
        degree: p.degree.clone(),
        pushed: false,
        spent: 0,
        pending: true,
    }
}

/// この challenge が決断 (プッシュ/差分買い) の対象になりうるか (静的判定・射影の除外にも使う)。
pub(super) fn decision_enabled(scenario: &Scenario, def: &crate::spine::ChallengeDef) -> bool {
    def.pushable.unwrap_or(false)
        || (scenario.spend_rules.is_some() && def.spendable.unwrap_or(true))
}

/// player が `from` stat から払える上限 = 現在値 − 宣言 min (払って死ぬ設計も作者が
/// min:0 + goal で書けば成立する — engine は止めない)。
fn spendable_amount(state: &GameState, scenario: &Scenario, from: &str) -> i64 {
    state.stat_of(PLAYER, from) - scenario.stat_bounds(PLAYER, from).0
}

/// プッシュが実行可能か (宣言 + 未プッシュ + 代償を払える)。
fn push_available(
    state: &GameState,
    scenario: &Scenario,
    def: &crate::spine::ChallengeDef,
    p: &crate::state::PendingDecision,
) -> bool {
    def.pushable.unwrap_or(false)
        && !p.pushed
        && scenario
            .push_cost
            .as_ref()
            .map_or(true, |pc| spendable_amount(state, scenario, &pc.from) >= pc.amount)
}

/// 差分買いの選択肢 (段階買い)。percentile は regular/hard/extreme の三段
/// (critical=01 は出目そのものなので買えない)、additive は success の一段。
/// **買えるのは支払える段だけ** (提示 = 実行可能、の一致)。
fn buy_options(
    state: &GameState,
    scenario: &Scenario,
    def: &crate::spine::ChallengeDef,
    p: &crate::state::PendingDecision,
) -> Vec<BuyOption> {
    let Some(sr) = &scenario.spend_rules else { return Vec::new() };
    if !def.spendable.unwrap_or(true) || p.pushed {
        return Vec::new();
    }
    let avail = spendable_amount(state, scenario, &sr.from);
    let rate = sr.rate.max(1);
    let mut out = Vec::new();
    if p.degree.is_some() {
        // percentile: 買い上げ先の閾値 (percentile_degree と同じ整数除算)。
        let dc = i64::from(p.dc);
        for (degree, threshold) in [("regular", dc), ("hard", dc / 2), ("extreme", dc / 5)] {
            let cost = (i64::from(p.roll) - threshold) * rate;
            if threshold >= 1 && cost > 0 && cost <= avail {
                out.push(BuyOption { degree: degree.into(), cost, from: sr.from.clone() });
            }
        }
    } else {
        // additive: 差分 = dc - total を埋めて成功に。
        let cost = (i64::from(p.dc) - p.total) * rate;
        if cost > 0 && cost <= avail {
            out.push(BuyOption { degree: "success".into(), cost, from: sr.from.clone() });
        }
    }
    out
}

/// 凍結すべきか = 実行可能な選択肢が一つでも在るか。「受け入れる」しか無い停止は無意味なので、
/// 選択肢ゼロ (宣言なし/払えない) なら凍結せず従来どおり即時確定する。
pub(super) fn decision_has_options(
    state: &GameState,
    scenario: &Scenario,
    def: &crate::spine::ChallengeDef,
    p: &crate::state::PendingDecision,
) -> bool {
    push_available(state, scenario, def, p) || !buy_options(state, scenario, def, p).is_empty()
}

/// 差分買いの 1 段 (提示層がボタンにする)。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuyOption {
    /// 買い上げ先: percentile = `regular`/`hard`/`extreme`、additive = `success`。
    pub degree: String,
    /// 支払い量 (差分 × rate)。
    pub cost: i64,
    /// 支払い元 stat (表示用)。
    pub from: String,
}

/// 先頭の決断待ちと、いま実行可能な選択肢 (提示層の決断 UI の素)。
#[derive(Debug, Clone, Serialize)]
pub struct DecisionOptions {
    pub pending: crate::state::PendingDecision,
    pub can_push: bool,
    /// プッシュの代償 (stat, 量)。None = 無償。
    pub push_cost: Option<(String, i64)>,
    pub buys: Vec<BuyOption>,
}

/// 先頭の決断待ちの選択肢を返す (無ければ None)。決断は先頭から順に (開帳→決断の直列)。
pub fn decision_options(state: &GameState, scenario: &Scenario) -> Option<DecisionOptions> {
    let p = state.pending_decisions.first()?;
    let def = scenario.challenge(&p.challenge)?;
    Some(DecisionOptions {
        pending: p.clone(),
        can_push: push_available(state, scenario, def, p),
        push_cost: scenario.push_cost.as_ref().map(|pc| (pc.from.clone(), pc.amount)),
        buys: buy_options(state, scenario, def, p),
    })
}

/// プレイヤーの決断。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub enum DecisionChoice {
    /// 失敗を受け入れる (凍結していた失敗帰結を適用)。
    Accept,
    /// プッシュ: 代償を払って 1 度だけ振り直す。結果は成否に依らず final。
    Push,
    /// 差分買い: `degree` まで買い上げて成功に変える。
    Buy { degree: String },
}

/// 決断の失敗 (UI が正しい選択肢だけ出していれば起きない防御的エラー)。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum DecisionError {
    /// 決断待ちが無い。
    NoPending,
    /// challenge 定義が見つからない (セーブ後に content が変わった等)。凍結は破棄済み。
    UnknownChallenge,
    /// この challenge はプッシュできない (宣言 false / 代償を払えない)。
    NotPushable,
    /// 買えない (spend_rules 無し / spendable false / 支払い不足 / 不正な段)。
    NotBuyable,
}

/// 決断の確定結果 (提示層が最終の判定行・語り・発火ビートを描く素)。
#[derive(Debug, Clone, Serialize)]
pub struct DecisionResolution {
    /// 最終の判定 (narration/sound 込み。pushed/spent が経緯を運ぶ)。
    pub check: CheckOutcome,
    /// 帰結 effects が振ったダイス (roll_stat 等) と発火ビート。
    pub rolls: Vec<RollOutcome>,
    pub stat_rolls: Vec<StatRollOutcome>,
    pub fired: Vec<FiredTrigger>,
    /// 差分買いの支払い (stat, 量)。
    pub spent: Option<(String, i64)>,
    /// プッシュの代償の支払い (stat, 量)。
    pub push_paid: Option<(String, i64)>,
}

/// 先頭の決断待ちを確定する (spec 18 Phase B の中枢)。
///
/// ここで初めて帰結が state に触れる: スロット解決 → フラグ直書き + effects 原子適用 →
/// トリガー settle → flag_turns 記録。turn は増えない (決断は同じ物語ターンの内側)。
/// プッシュの振り直しは本流 RNG を消費する (決定論: 同 seed + 同じ選択列 → 同じ出目)。
pub fn resolve_decision(
    state: &mut GameState,
    scenario: &Scenario,
    choice: DecisionChoice,
) -> Result<DecisionResolution, DecisionError> {
    let Some(p) = state.pending_decisions.first().cloned() else {
        return Err(DecisionError::NoPending);
    };
    let Some(def) = scenario.challenge(&p.challenge) else {
        // content 差し替え等の防御: 凍結を破棄する (帰結は永遠に適用できないので抱えない)。
        state.pending_decisions.remove(0);
        return Err(DecisionError::UnknownChallenge);
    };
    let is_percentile = p.degree.is_some();

    let flags_before: BTreeSet<String> =
        state.flags.iter().filter(|(_, v)| **v).map(|(k, _)| k.clone()).collect();
    let mut rolls = Vec::new();
    let mut scratch_checks = Vec::new();
    let mut stat_rolls = Vec::new();
    let mut spent = None;
    let mut push_paid = None;

    // 決断ごとに最終スロットと最終判定値を確定する。
    let (slot, check) = match choice {
        DecisionChoice::Accept => {
            let slot = if is_percentile {
                resolve_degree_slot(def, "failure")
            } else {
                def.on_failure.as_ref()
            };
            (slot, pending_check(&p))
        }
        DecisionChoice::Buy { degree } => {
            let option = buy_options(state, scenario, def, &p)
                .into_iter()
                .find(|b| b.degree == degree)
                .ok_or(DecisionError::NotBuyable)?;
            // 支払い (afford 済み・宣言 min まで)。
            let next = state.stat_of(PLAYER, &option.from) - option.cost;
            state.set_stat(PLAYER, &option.from, clamp_stat(scenario, PLAYER, &option.from, next));
            spent = Some((option.from.clone(), option.cost));
            let slot = if is_percentile {
                resolve_degree_slot(def, &option.degree)
            } else {
                def.on_success.as_ref()
            };
            let mut check = pending_check(&p);
            check.success = true;
            check.spent = option.cost;
            if is_percentile {
                check.degree = Some(option.degree);
            }
            (slot, check)
        }
        DecisionChoice::Push => {
            if !push_available(state, scenario, def, &p) {
                return Err(DecisionError::NotPushable);
            }
            // 代償 (任意) を先に払う — 振り直しは代償込みの決断。
            if let Some(pc) = &scenario.push_cost {
                let next = state.stat_of(PLAYER, &pc.from) - pc.amount;
                state.set_stat(PLAYER, &pc.from, clamp_stat(scenario, PLAYER, &pc.from, next));
                push_paid = Some((pc.from.clone(), pc.amount));
            }
            let mut check = pending_check(&p);
            check.pushed = true;
            let slot = if is_percentile {
                let roll2 = state.rng.roll(100);
                let (deg2, success2) = percentile_degree(roll2, i64::from(p.dc));
                check.roll = roll2;
                check.total = i64::from(roll2);
                check.degree = Some(deg2.to_string());
                check.success = success2;
                if success2 {
                    resolve_degree_slot(def, deg2)
                } else {
                    // 押した失敗はより悪い: on_push_failure → (fumble なら on_fumble) → on_failure。
                    def.on_push_failure.as_ref().or_else(|| {
                        if deg2 == "fumble" {
                            def.on_fumble.as_ref().or(def.on_failure.as_ref())
                        } else {
                            def.on_failure.as_ref()
                        }
                    })
                }
            } else {
                // additive の振り直し。tier は最初の自然出目だけの劇 — 振り直しでは判定しない
                // (会心/大失敗の二重抽選を作らない)。count/times も元の式のまま振り直す。
                let roll2: u32 = (0..p.count.max(1)).map(|_| state.rng.roll(p.sides)).sum();
                let total2 = i64::from(roll2) * p.times.max(1) + p.modifier;
                let success2 = total2 >= i64::from(p.dc);
                check.roll = roll2;
                check.total = total2;
                check.success = success2;
                if success2 {
                    def.on_success.as_ref()
                } else {
                    def.on_push_failure.as_ref().or(def.on_failure.as_ref())
                }
            };
            (slot, check)
        }
    };

    // 凍結を解いてから帰結を適用する (帰結が別の決断を生むことは無い —
    // effects に attempt_challenge は validate が遮断済み)。
    state.pending_decisions.remove(0);

    let mut check = check;
    // spec 21: 帰結 effects の中に確定行動があればその結末文もビートへ (apply と同型)。
    let mut certain_beats = Vec::new();
    if let Some(o) = slot {
        if let Some(flag) = &o.flag {
            state.flags.insert(flag.clone(), true);
        }
        if !o.effects.is_empty() {
            let effect_delta = StateDelta::new(String::new(), o.effects.clone());
            apply_ops(state, scenario, &effect_delta, &mut rolls, &mut scratch_checks, &mut stat_rolls, &mut certain_beats);
        }
        check.narration = o.narration.clone();
        check.sound = o.sound.clone();
    }
    check.pending = false;

    // 帰結からの発火 (apply と同じ settle) と、真化フラグのターン刻印。
    let mut fired = fire_triggers(state, scenario, &mut rolls, &mut scratch_checks, &mut stat_rolls);
    if !certain_beats.is_empty() {
        certain_beats.append(&mut fired);
        fired = certain_beats;
    }
    let newly_true: Vec<String> = state
        .flags
        .iter()
        .filter(|(k, v)| **v && !flags_before.contains(*k))
        .map(|(k, _)| k.clone())
        .collect();
    for key in newly_true {
        state.flag_turns.insert(key, state.turn);
    }

    Ok(DecisionResolution { check, rolls, stat_rolls, fired, spent, push_paid })
}
