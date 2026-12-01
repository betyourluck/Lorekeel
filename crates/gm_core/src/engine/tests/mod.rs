// =============================================================================
// PoC: 正本エンジンの実証 (Red→Green)
// クラウドLLM を繋ぐ前に、最重要の「裁定」脚をテストで固める。
// =============================================================================

use super::*;
use crate::reason::RejectReason;
use crate::state::{RngState, StateOp, PLAYER};

// 密室脱出シナリオをコンパイル時に埋め込む (cwd 非依存)。
const LOCKED_ROOM: &str = include_str!("../../../fixtures/locked_room.yaml");
// 数値の最小盤面。
const STRENGTH_TRIAL: &str = include_str!("../../../fixtures/strength_trial.yaml");
// キャラ別ステータスの最小盤面。
const HEROINE_ROUTE: &str = include_str!("../../../fixtures/heroine_route.yaml");
// 反応ビート (Phase C) の最小盤面。
const TRIGGER_RECALL: &str = include_str!("../../../fixtures/trigger_recall.yaml");
// 閉世界 capability (スキル覚醒) の最小盤面。
const SKILL_AWAKENING: &str = include_str!("../../../fixtures/skill_awakening.yaml");
// NPC inventory + 譲渡 (give_item) の最小盤面。
const GIFT: &str = include_str!("../../../fixtures/gift.yaml");
// 技能判定の大失敗が世界を変える (fumble-as-trigger, PoC-1) の最小盤面。
const FUMBLE_CHECK: &str = include_str!("../../../fixtures/fumble_check.yaml");

fn scenario() -> Scenario {
    Scenario::from_yaml(LOCKED_ROOM).expect("locked_room.yaml がパースできること")
}

fn trial() -> Scenario {
    Scenario::from_yaml(STRENGTH_TRIAL).expect("strength_trial.yaml がパースできること")
}

fn route() -> Scenario {
    Scenario::from_yaml(HEROINE_ROUTE).expect("heroine_route.yaml がパースできること")
}

fn recall() -> Scenario {
    Scenario::from_yaml(TRIGGER_RECALL).expect("trigger_recall.yaml がパースできること")
}

fn awakening() -> Scenario {
    Scenario::from_yaml(SKILL_AWAKENING).expect("skill_awakening.yaml がパースできること")
}

fn gift() -> Scenario {
    Scenario::from_yaml(GIFT).expect("gift.yaml がパースできること")
}

fn fumble() -> Scenario {
    Scenario::from_yaml(FUMBLE_CHECK).expect("fumble_check.yaml がパースできること")
}

/// アリスの好感度を増やす delta (発火条件を跨ぐための糖衣)。
fn raise_affection(amount: i64) -> StateDelta {
    d(vec![StateOp::AdjustStat {
        entity: "alice".into(),
        key: "好感度".into(),
        delta: amount,
    }])
}

fn fresh(sc: &Scenario) -> GameState {
    GameState::new(sc.start.clone(), 42)
}

fn d(ops: Vec<StateOp>) -> StateDelta {
    StateDelta::new("", ops)
}

mod basics;
mod challenge;
mod campaign;
mod flags;
mod vote;
mod lints;
mod projection;
mod declarations;
mod stats;
mod triggers;
mod presence;
mod items;
mod skills;
mod challenge_rules;
mod presentation;
mod percentile;
mod decision;
mod contest;
mod expr;
mod reseed;
