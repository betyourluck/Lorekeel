//! 対決 (contest) — 決着まで LLM を介さない交互振り (spec 18 Phase C)。

use super::*;
use super::apply::{apply_ops, fire_triggers};

// =============================================================================
// 対決 (contest) — 決着まで LLM を介さない交互振り (spec 18 Phase C)
//
// attempt_contest (LLM が「開く」) の後、ラウンドはプレイヤーと engine が直接回す。
// 1 ラウンド = 双方が振って比較 → player 視点の on_win/on_lose/on_tie を原子適用 →
// until/max_rounds/goal で決着。何交換でも LLM は 1 往復 (開始の語りと決着後の digest)。
// =============================================================================

/// 対決 1 ラウンドの結果 (提示層が両者の出目・帰結・決着を描く素)。
#[derive(Debug, Clone, Serialize)]
pub struct ContestRound {
    /// player 側の振り (success = このラウンドに勝ったか)。
    pub player: CheckOutcome,
    /// 相手側の振り (success = 相手が勝ったか)。
    pub opponent: CheckOutcome,
    /// player 視点のラウンド帰結: `win` / `lose` / `tie`。
    pub outcome: String,
    /// 適用された帰結スロットの narration / sound (無ければ空)。
    pub narration: String,
    pub sound: String,
    /// 帰結 effects が振ったダイスと発火ビート。
    pub rolls: Vec<RollOutcome>,
    pub stat_rolls: Vec<StatRollOutcome>,
    pub fired: Vec<FiredTrigger>,
    /// 決着したら Some (このラウンドで対決が閉じた)。
    pub ended: Option<ContestEnd>,
}

/// 対決の決着 (digest の素)。
#[derive(Debug, Clone, Serialize)]
pub struct ContestEnd {
    pub contest: String,
    pub description: String,
    pub rounds: u32,
    pub wins: u32,
    pub losses: u32,
    pub ties: u32,
    /// 決着理由: `until` (決着条件成立) / `max_rounds` (上限打ち切り) / `goal` (goal 到達)。
    pub reason: String,
}

/// 対決ラウンドの失敗 (UI が正しく回していれば起きない防御的エラー)。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum ContestError {
    /// 進行中の対決が無い。
    NoContest,
    /// contest 定義が見つからない (セーブ後に content が変わった等)。進行中の帳簿は破棄済み。
    UnknownContest,
}

/// 判定主体の修正/目標の素値 (spec 19): `expr` があれば式を現在値で評価、無ければ stat 現在値。
/// validate 済みの式が前提 — 万一パース不能なら 0 (安全側・load 時に弾かれているはず)。
pub(super) fn stat_or_expr(
    state: &GameState,
    entity: &str,
    stat: &Option<String>,
    expr: &Option<String>,
) -> i64 {
    if let Some(xsrc) = expr {
        return crate::expr::parse_expr(xsrc).map(|x| x.eval(state, entity)).unwrap_or(0);
    }
    stat.as_ref().map_or(0, |s| state.stat_of(entity, s))
}

/// percentile degree の強さ順位 (対抗比較用)。大きいほど良い。
pub(super) fn degree_rank(degree: &str) -> u8 {
    match degree {
        "critical" => 5,
        "extreme" => 4,
        "hard" => 3,
        "regular" => 2,
        "failure" => 1,
        _ => 0, // fumble
    }
}

/// 対決を 1 ラウンド進める (spec 18 Phase C の中枢)。
///
/// RNG は player → 相手の順で消費する (決定論)。帰結スロットの適用・トリガー settle・
/// flag_turns は resolve_decision と同じ流儀。決着 (until / max_rounds / goal 到達) で
/// `pending_contest` を閉じ、[`ContestEnd`] を返す。turn は増えない (対決は 1 ターンの内側)。
pub fn contest_round(
    state: &mut GameState,
    scenario: &Scenario,
) -> Result<ContestRound, ContestError> {
    let Some(pending) = state.pending_contest.clone() else {
        return Err(ContestError::NoContest);
    };
    let Some(def) = scenario.contest(&pending.contest) else {
        state.pending_contest = None; // 定義が消えた対決は続行不能 — 帳簿を破棄 (防御)
        return Err(ContestError::UnknownContest);
    };
    let is_percentile = def.resolution == crate::spine::Resolution::Percentile;
    // validate 済みの定義なので解決は成功するはずだが、防御的に inline 0 面へフォールバック。
    let p_spec = scenario.resolve_roll(PLAYER, &def.player_roll).unwrap_or_default();
    let o_spec = scenario.resolve_roll(&def.opponent, &def.opponent_roll).unwrap_or_default();

    // 1 振り (side): additive = 1d{sides}+stat+bonus / percentile = 1d100 ≤ stat+bonus。
    let mut roll_side = |entity: &str, spec: &crate::spine::RollSpec| -> CheckOutcome {
        // stat 現在値 or 式修正 (spec 19)。
        let stat_mod = stat_or_expr(state, entity, &spec.stat, &spec.expr);
        if is_percentile {
            let roll = state.rng.roll(100);
            let target = stat_mod + spec.bonus;
            let (degree, _) = percentile_degree(roll, target);
            CheckOutcome {
                entity: entity.to_string(),
                stat: spec.stat.clone().unwrap_or_default(),
                sides: 100,
                count: 1,
                times: 1,
                roll,
                modifier: spec.bonus,
                total: i64::from(roll),
                dc: target.clamp(0, i64::from(u32::MAX)) as u32,
                success: false, // 勝敗確定後に上書き
                tier: None,
                narration: String::new(),
                sound: String::new(),
                degree: Some(degree.to_string()),
                pushed: false,
                spent: 0,
                pending: false,
            }
        } else {
            let cnt = spec.count.max(1);
            let roll: u32 = (0..cnt).map(|_| state.rng.roll(spec.sides.max(1))).sum();
            let modifier = stat_mod + spec.bonus;
            CheckOutcome {
                entity: entity.to_string(),
                stat: spec.stat.clone().unwrap_or_default(),
                sides: spec.sides.max(1),
                count: spec.count.max(1),
                times: spec.times.max(1),
                roll,
                modifier,
                total: i64::from(roll) * spec.times.max(1) + modifier,
                dc: 0, // 対抗は DC でなく相手の合計と比べる
                success: false,
                tier: None,
                narration: String::new(),
                sound: String::new(),
                degree: None,
                pushed: false,
                spent: 0,
                pending: false,
            }
        }
    };
    let mut player = roll_side(PLAYER, &p_spec);
    let mut opponent = roll_side(&def.opponent, &o_spec);

    // 比較: additive = 合計 / percentile = degree 順位 → 同位なら目標値の高い側 (CoC7 準拠)。
    let outcome: &str = if is_percentile {
        let pr = degree_rank(player.degree.as_deref().unwrap_or("failure"));
        let or = degree_rank(opponent.degree.as_deref().unwrap_or("failure"));
        match pr.cmp(&or) {
            std::cmp::Ordering::Greater => "win",
            std::cmp::Ordering::Less => "lose",
            std::cmp::Ordering::Equal => match player.dc.cmp(&opponent.dc) {
                std::cmp::Ordering::Greater => "win",
                std::cmp::Ordering::Less => "lose",
                std::cmp::Ordering::Equal => "tie",
            },
        }
    } else {
        match player.total.cmp(&opponent.total) {
            std::cmp::Ordering::Greater => "win",
            std::cmp::Ordering::Less => "lose",
            std::cmp::Ordering::Equal => "tie",
        }
    };
    player.success = outcome == "win";
    opponent.success = outcome == "lose";

    // 帰結スロット (player 視点) を原子適用 — resolve_decision と同じ流儀。
    let slot = match outcome {
        "win" => def.on_win.as_ref(),
        "lose" => def.on_lose.as_ref(),
        _ => def.on_tie.as_ref(),
    };
    let flags_before: BTreeSet<String> =
        state.flags.iter().filter(|(_, v)| **v).map(|(k, _)| k.clone()).collect();
    let mut rolls = Vec::new();
    let mut scratch_checks = Vec::new();
    let mut stat_rolls = Vec::new();
    // spec 21: 帰結 effects の中に確定行動があればその結末文もビートへ (apply と同型)。
    let mut certain_beats = Vec::new();
    let (mut narration, mut sound) = (String::new(), String::new());
    if let Some(o) = slot {
        if let Some(flag) = &o.flag {
            state.flags.insert(flag.clone(), true);
        }
        if !o.effects.is_empty() {
            let effect_delta = StateDelta::new(String::new(), o.effects.clone());
            apply_ops(state, scenario, &effect_delta, &mut rolls, &mut scratch_checks, &mut stat_rolls, &mut certain_beats);
        }
        narration = o.narration.clone();
        sound = o.sound.clone();
    }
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

    // 帳簿の更新と決着判定。
    let mut tally = pending;
    tally.rounds += 1;
    match outcome {
        "win" => tally.wins += 1,
        "lose" => tally.losses += 1,
        _ => tally.ties += 1,
    }
    let reason = if def.until.as_ref().is_some_and(|g| g.eval(state, scenario)) {
        Some("until")
    } else if scenario.reached(state).is_some() {
        // 決着条件の書き漏れでも goal 到達 (死亡等) で必ず閉じる安全弁。
        Some("goal")
    } else if tally.rounds >= def.max_rounds.max(1) {
        Some("max_rounds")
    } else {
        None
    };
    let ended = reason.map(|r| ContestEnd {
        contest: tally.contest.clone(),
        description: def.description.clone(),
        rounds: tally.rounds,
        wins: tally.wins,
        losses: tally.losses,
        ties: tally.ties,
        reason: r.to_string(),
    });
    state.pending_contest = if ended.is_some() { None } else { Some(tally) };

    Ok(ContestRound {
        player,
        opponent,
        outcome: outcome.to_string(),
        narration,
        sound,
        rolls,
        stat_rolls,
        fired,
        ended,
    })
}
