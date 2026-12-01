//! 正本の裁定者。LLM の提案を裁き、受理時のみ原子的に state を更新する。

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::reason::RejectReason;
use crate::spine::{ImageHold, ImageMode, Scenario, TakeMode};
use crate::state::{GameState, RngState, StateDelta, StateOp, TriggerId, PLAYER};

mod adjudicate;
mod apply;
mod contest;
mod decision;

pub use adjudicate::adjudicate;
pub use apply::{apply, present_on_arrival};
pub use contest::{contest_round, ContestEnd, ContestError, ContestRound};
pub use decision::{
    decision_options, resolve_decision, BuyOption, DecisionChoice, DecisionError, DecisionOptions,
    DecisionResolution,
};

/// 裁定結果。`Reject` は**構造化された**理由を含む (文面は提示層が言語ごとに生成)。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum Verdict {
    Accept,
    Reject { reasons: Vec<RejectReason> },
}

impl Verdict {
    pub fn is_accept(&self) -> bool {
        matches!(self, Verdict::Accept)
    }
}

/// ダイスの出目。エンジンが振った結果であり、LLM は関与しない。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollOutcome {
    pub sides: u32,
    pub dc: u32,
    pub result: u32,
    pub success: bool,
}

/// 可変量ダイス ([`StateOp::RollStat`]) の監査記録 (spec 16)。
/// 「SAN -4 (1d6=4)」を提示層が組み立てる素材 — 出目まで再現・監査可能。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatRollOutcome {
    pub entity: String,
    pub key: String,
    pub count: u32,
    pub sides: u32,
    pub bonus: i64,
    /// 各ダイスの素の出目 (count 個)。
    pub rolls: Vec<u32>,
    /// stat に適用された符号付きの変化量 (negate 込み・clamp 前の意図量)。
    pub amount: i64,
}

fn one_u32() -> u32 {
    1
}
fn one_i64() -> i64 {
    1
}

/// 技能判定の結果。`{count}d{sides} × times + modifier` を振り `total >= dc` で成否
/// (既定 1d・×1 = 従来形)。LLM は出目も合計も持てない。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckOutcome {
    pub entity: String,
    pub stat: String,
    pub sides: u32,
    /// ダイス個数 (既定 1)。`{count}d{sides}` — roll は**素の合計** (2026-07-20)。
    #[serde(default = "one_u32")]
    pub count: u32,
    /// 出目の乗数 (既定 1)。`total = 合計 × times + 修正` (3D6×5 系。乗算は出目だけ)。
    #[serde(default = "one_i64")]
    pub times: i64,
    pub roll: u32,
    pub modifier: i64,
    pub total: i64,
    pub dc: u32,
    pub success: bool,
    /// 該当した極 (tier) 名 (authored challenge の大失敗/大成功)。素の判定や非クリティカルでは `None`。
    #[serde(default)]
    pub tier: Option<String>,
    /// authored challenge の結末ナレーション (on_success/on_failure/tier の narration を解決したもの)。
    /// **毎回・同ターン**に提示層が出す (非 latch=繰り返す失敗も毎回語れる)。無ければ空文字。
    #[serde(default)]
    pub narration: String,
    /// authored challenge の結末効果音のアセット ID (on_success/on_failure/tier の sound を
    /// 解決したもの)。**engine 非解釈の不透明 string** (narration と同列の語り素材)。提示層が
    /// `audios/` から解決し one-shot 再生する。無ければ空文字。
    #[serde(default)]
    pub sound: String,
    /// d100 ロールアンダー判定の成功度 (spec 16)。`critical`/`extreme`/`hard`/`regular`/
    /// `failure`/`fumble` の機械 id (表示は提示層の言語表で変換)。加算式判定・旧セーブは `None`。
    /// percentile では `total`=出目 / `dc`=実効目標値 / `modifier`=目標値への修正合算、と
    /// 既存フィールドの意味が変わる (表示は degree の有無で書式分岐)。
    #[serde(default)]
    pub degree: Option<String>,
    /// spec 18 Phase B: プッシュ (振り直し) を経て確定した判定か。還流 (check_outcome_note) と
    /// 表示が「押して振り直した」を語る素。
    #[serde(default)]
    pub pushed: bool,
    /// spec 18 Phase B: 差分買いで支払った量 (0 = 買っていない)。還流と表示の素。
    #[serde(default)]
    pub spent: i64,
    /// spec 18 Phase B: この判定が**決断待ちで凍結中**か (帰結未適用・narration 無し)。
    /// 提示層は開帳後に決断 UI を出し、resolve_decision の結果 (最終 CheckOutcome) で上書きする。
    #[serde(default)]
    pub pending: bool,
}

/// 発火したトリガー (Phase C)。`narration` は語りへ注入する指示。
///
/// `recall` は Memoria 橋渡しの cue を**そのまま passthrough** したもの (engine は解釈しない)。
/// 上位 (harness) が `recall` を Memoria で解決して伏線を語りに注入する。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiredTrigger {
    pub id: TriggerId,
    pub narration: String,
    pub recall: Option<String>,
    /// 発火時のイベント CG (画像 ID)。`Trigger.image` を passthrough (engine は解釈しない)。
    pub image: Option<String>,
    /// イベント CG の表示モード。`Trigger.image_mode` を passthrough。
    pub image_mode: Option<ImageMode>,
    /// イベント CG の保持。`Trigger.image_hold` を passthrough (解釈は提示層)。
    pub image_hold: Option<ImageHold>,
    /// 発火時の SE (効果音 ID)。`Trigger.sound` を passthrough (engine は解釈しない)。
    pub sound: Option<String>,
}

/// デルタ受理時の適用結果。ダイスの出目と、その適用が連鎖発火させたトリガー群。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyOutcome {
    /// `request_roll` とトリガー効果が振ったダイスの出目 (適用順)。
    pub rolls: Vec<RollOutcome>,
    /// この適用で行われた技能判定の結果。次ターンの語りに還流する。
    pub checks: Vec<CheckOutcome>,
    /// 可変量ダイス (`roll_stat`) の監査記録 (spec 16)。「SAN -4 (1d6=4)」の素材。
    pub stat_rolls: Vec<StatRollOutcome>,
    /// この適用で発火した反応ビート (authored 順・連鎖含む)。語りに注入する。
    pub fired: Vec<FiredTrigger>,
}

/// d100 ロールアンダーの成功度 (spec 16 の凍結ルール・CoC7 準拠)。純関数。
///
/// 判定順は **critical 先勝ち** (`01` は常に成功 — 現行定義では fumble 帯と交差しないが、
/// 将来拡張でもこの原則が壊れない順序を固定する)。fumble は**有効目標値**基準
/// (v1 = stat + modifiers。将来「ハード成功要求」等を足す場合もその実効値で `< 50` を見る)。
/// 目標値 0 以下でも `01` は critical 成功を保証する。整数除算 (端数切り捨て = 原典どおり)。
pub fn percentile_degree(roll: u32, target: i64) -> (&'static str, bool) {
    if roll == 1 {
        return ("critical", true);
    }
    if roll == 100 || (target < 50 && roll >= 96) {
        return ("fumble", false);
    }
    let r = i64::from(roll);
    if r <= target / 5 {
        ("extreme", true)
    } else if r <= target / 2 {
        ("hard", true)
    } else if r <= target {
        ("regular", true)
    } else {
        ("failure", false)
    }
}

/// percentile challenge の degree → 帰結スロット解決 (spec 16 のフォールバック連鎖)。
/// 上位成功は自分のスロット → 無ければ次段 (critical → extreme → hard → on_success /
/// fumble → on_failure)。`apply_ops` と `guaranteed_challenge_effects` が共有する
/// (適用と射影の乖離を構造的に防ぐ — spec 09 と同じ原則)。
fn resolve_degree_slot<'a>(
    def: &'a crate::spine::ChallengeDef,
    degree: &str,
) -> Option<&'a crate::spine::ChallengeOutcome> {
    match degree {
        "critical" => def
            .on_critical
            .as_ref()
            .or(def.on_extreme.as_ref())
            .or(def.on_hard.as_ref())
            .or(def.on_success.as_ref()),
        "extreme" => def.on_extreme.as_ref().or(def.on_hard.as_ref()).or(def.on_success.as_ref()),
        "hard" => def.on_hard.as_ref().or(def.on_success.as_ref()),
        "regular" => def.on_success.as_ref(),
        "fumble" => def.on_fumble.as_ref().or(def.on_failure.as_ref()),
        _ => def.on_failure.as_ref(),
    }
}

/// stat を宣言された境界 `[min, max]` に収める。max 未宣言なら上限なし。
fn clamp_stat(scenario: &Scenario, entity: &str, key: &str, value: i64) -> i64 {
    let (min, max) = scenario.stat_bounds(entity, key);
    let v = value.max(min);
    max.map_or(v, |m| v.min(m))
}

/// クリア条件を満たしているか (いずれかのエンディングに到達したか)。
pub fn is_goal(state: &GameState, scenario: &Scenario) -> bool {
    scenario.reached(state).is_some()
}

#[cfg(test)]
mod tests;
