//! Kataribe デスクトップ殻のバックエンド (Tauri2)。
//!
//! 役割は **harness のターンループを Tauri command で叩くだけ**。正本 (gm_core) も
//! ナレーター脚 (llm_client) も裁定結線 (harness) も一切変えない。CLI `play` を GUI に
//! 置き換えた「提示経路」であり、状態の真実は終始 backend (GameState) が握る。frontend は
//! 状態を持たず、command が返す view DTO を描画するだけ。
//!
//! command:
//! - `new_game(scenario_path?)`: シナリオ + characters + 伏線をロードし初期 state を作って session に格納
//! - `play_turn(action)`: session を lock し run_turn → 発火 recall を pending_lore に持ち越し → view を返す

mod build_job;
mod edit_assist;
mod editor;
mod editor_lint;
mod editor_vocab;
mod image_gen;
mod image_history;
mod tts;
mod ref_stock;
mod rename;
mod secret_store;
pub use rename::migrate_webview_storage;
mod relay;
mod settings_store;
mod site;
mod update;

use std::path::{Component, Path, PathBuf};

use gm_core::{is_goal, CheckOutcome, GameState, ImageHold, ImageMode, Lang, Scenario, PLAYER};
use harness::{
    advance_campaign_injected, carryover_narration, chronicle_entry, is_campaign_entry,
    load_campaign_package, load_lore, load_module_injected, load_package, load_session,
    read_manifest, resolve_asset, resolve_recall, run_turn, save_session, AssetKind, Campaign,
    FiredBeat,
    CampaignMemory, LoreStore, MemoryFragment, ModuleId, PackageManifest, SavedContent,
    SessionSave, Summarizer, Synopsis, SynopsisJob, TurnLog, TurnOutcome, SAVE_VERSION,
};
use llm_client::{CacheStat, ImageLedger, LlmClient, LlmConfig, LlmLedger, LoggedUsageEvent, UsageEvent, UsageSink};
use serde::{Deserialize, Serialize};
use tauri::Manager;
use tokio::sync::Mutex;

/// 1 ターンあたりの再生成上限 (CLI `play` と同値)。
const MAX_ATTEMPTS: u32 = 4;
/// 初期 RNG seed を決める。既定は**新しいゲームごとに変える** (時刻由来) — 固定 seed だと
/// 配役 (role_assignment) も出目列も毎回同一になる (実プレイ発見: 主人公が常に占い師)。
/// 再現したい時は `LOREKEEL_SEED=42`。seed は RngState に保存されオートセーブにも残る。
fn resolve_seed() -> u64 {
    if let Some(v) = harness::env_var("SEED") {
        if let Ok(n) = v.trim().parse::<u64>() {
            return n;
        }
    }
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(42)
}
/// 既定パッケージ (リポジトリ root からの相対フォルダ)。
const DEFAULT_PACKAGE: &str = "packages/escape";

// =============================================================================
// frontend 向け view DTO (状態の真実ではなく、描画用スナップショット)
// =============================================================================

#[derive(Serialize)]
struct StatView {
    key: String,
    value: i64,
}

#[derive(Serialize)]
struct EntityView {
    id: String,
    stats: Vec<StatView>,
    /// 獲得済みの能力 (閉世界 capability)。ここに無い能力は存在しない。
    skills: Vec<String>,
    /// 所持物 (閉世界)。NPC は譲渡 (GiveItem) でのみ受け取る。
    items: Vec<String>,
    /// 文字列属性 (クラス/職業/種族 等。可変。トリガーで書き換わる)。
    attributes: Vec<StatStrView>,
    /// 設定・背景・性向 (authored の語り素材、CharacterDef.profile / Protagonist.profile)。
    /// プロフィールダイアログの本文。無ければ空。
    profile: String,
}

/// 文字列属性の 1 エントリ (key=value)。
#[derive(Serialize)]
struct StatStrView {
    key: String,
    value: String,
}

#[derive(Serialize)]
struct StateView {
    turn: u32,
    /// 現在地の LocationId (機械用セレクタ)。
    location: String,
    /// 現在地の表示名 (`Location.title`)。空なら frontend が id へフォールバック。
    location_title: String,
    inventory: Vec<String>,
    flags: Vec<FlagView>,
    entities: Vec<EntityView>,
    goal_reached: bool,
    /// このモジュールの名前付き goal (目標) の一覧 (authored 順)。
    /// プレイヤーに「何を目指せる盤面か」を示す (when/narration はネタバレゆえ出さない。
    /// hint は作者が意図的に開示する道しるべ)。単一 goal (無名・後方互換) のシナリオでは空。
    goals: Vec<GoalView>,
    /// 到達した goal の id (一覧のハイライト用)。未到達なら None。
    reached_goal: Option<String>,
    /// パーティのロスター (spec 23 (b)。作者宣言 `Scenario.party` = 人間が embody できる仲間)。
    /// 卓の席割りでゲストに割り当て可能な entity の候補。単騎/非 co-op では空。
    party: Vec<String>,
}

/// フラグ一覧の 1 エントリ。title は表示名 (flag_titles、空なら frontend が key へフォールバック)、
/// cause は「何をして立ったか」= flag_turns (真化ターン) を chronicle の該当ターン要約と join した文。
#[derive(Serialize)]
struct FlagView {
    key: String,
    title: String,
    /// 立ったターン (flag_turns)。無ければ None (旧セーブ等)。
    turn: Option<u32>,
    /// 立った経緯 (chronicle の該当ターン要約)。無ければ None。
    cause: Option<String>,
}

/// 目標一覧の 1 エントリ (id + 表示名 + プレイヤー向けヒント)。
#[derive(Serialize)]
struct GoalView {
    id: String,
    /// 人間向けの表示名 (id は機械用セレクタ)。空なら frontend が id へフォールバック。
    title: String,
    /// 「何をすればだいたい行けるか」の authored ヒント。空なら表示なし。
    hint: String,
}

#[derive(Serialize)]
struct RollView {
    sides: u32,
    dc: u32,
    result: u32,
    success: bool,
}

/// 技能判定の結果 view。
#[derive(Serialize)]
struct CheckView {
    entity: String,
    stat: String,
    sides: u32,
    /// ダイス個数 (既定 1)。roll は素の合計 (3D6×5 系、2026-07-20)。
    count: u32,
    /// 出目の乗数 (既定 1)。total = 合計×times+修正。
    times: i64,
    roll: u32,
    modifier: i64,
    total: i64,
    dc: u32,
    success: bool,
    /// authored challenge の結末ナレーション (毎回・同ターン)。無ければ空。
    narration: String,
    /// authored challenge の結末効果音の**アセット ID** (scenario の欄の値そのまま。解決は各クライアントが
    /// `resolve_asset_path` で行う = spec 23 Phase A → one-shot 再生)。無ければ None。
    sound: Option<String>,
    /// d100 ロールアンダー判定の成功度 (spec 16)。critical/extreme/hard/regular/failure/fumble
    /// の機械 id (表示は frontend の言語表)。加算式判定は None。
    degree: Option<String>,
    /// spec 18 Phase B: プッシュ (振り直し) を経て確定した判定か。
    pushed: bool,
    /// spec 18 Phase B: 差分買いで支払った量 (0 = 買っていない)。
    spent: i64,
    /// spec 18 Phase B: 決断待ちで凍結中か (帰結未適用・結末文なし。決断 UI が続く)。
    pending: bool,
}

/// 差分買いの 1 段 (決断 UI のボタン素材。spec 18 Phase B)。
#[derive(Serialize)]
struct BuyOptionView {
    /// 買い上げ先: percentile = regular/hard/extreme、additive = success。
    degree: String,
    cost: i64,
    /// 支払い元 stat (表示用)。
    from: String,
    /// 支払い後の残量 (表示用 —「残 41」)。
    remaining: i64,
}

/// 決断待ちの判定と選択肢 (spec 18 Phase B)。TurnView/GameView に載り、frontend が
/// 開帳後に決断パネルを出す。決断が確定するまで次のターンは回せない。
#[derive(Serialize)]
struct DecisionView {
    challenge: String,
    entity: String,
    stat: String,
    can_push: bool,
    /// プッシュの代償 (stat, 量)。無償なら None。
    push_cost_from: Option<String>,
    push_cost_amount: Option<i64>,
    buys: Vec<BuyOptionView>,
}

/// 進行中の対決の view (spec 18 Phase C)。frontend の ContestPanel の素。
#[derive(Serialize)]
struct ContestView {
    contest: String,
    description: String,
    opponent: String,
    /// 相手の表示名 (CharacterDef.name。無ければ id)。
    opponent_name: String,
    rounds: u32,
    wins: u32,
    losses: u32,
    ties: u32,
}

fn contest_view(state: &GameState, scenario: &Scenario) -> Option<ContestView> {
    let p = state.pending_contest.as_ref()?;
    let def = scenario.contest(&p.contest)?;
    Some(ContestView {
        contest: p.contest.clone(),
        description: def.description.clone(),
        opponent: def.opponent.clone(),
        opponent_name: scenario
            .characters
            .get(&def.opponent)
            .map(|c| c.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| def.opponent.clone()),
        rounds: p.rounds,
        wins: p.wins,
        losses: p.losses,
        ties: p.ties,
    })
}

/// 先頭の決断待ちを view にする (無ければ None)。
fn decision_view(state: &GameState, scenario: &Scenario) -> Option<DecisionView> {
    let opts = gm_core::decision_options(state, scenario)?;
    Some(DecisionView {
        challenge: opts.pending.challenge.clone(),
        entity: opts.pending.entity.clone(),
        stat: opts.pending.stat.clone(),
        can_push: opts.can_push,
        push_cost_from: opts.push_cost.as_ref().map(|(f, _)| f.clone()),
        push_cost_amount: opts.push_cost.as_ref().map(|(_, a)| *a),
        buys: opts
            .buys
            .into_iter()
            .map(|b| BuyOptionView {
                remaining: state.stat_of(PLAYER, &b.from) - b.cost,
                degree: b.degree,
                cost: b.cost,
                from: b.from,
            })
            .collect(),
    })
}

/// 可変量ダイス (`roll_stat`) の監査 view (spec 16)。「SAN -4 (1d6=4)」の素材。
#[derive(Serialize)]
struct StatRollView {
    entity: String,
    key: String,
    count: u32,
    sides: u32,
    bonus: i64,
    rolls: Vec<u32>,
    amount: i64,
}

/// 発火した反応ビート + recall された伏線 (語りに織り込む素材)。
#[derive(Serialize)]
struct BeatView {
    narration: String,
    recalled: Vec<String>,
    /// 発火時のイベント CG の**アセット ID** (解決は各クライアントが `resolve_asset_path`)。無ければ None。
    image: Option<String>,
    /// イベント CG の表示モード ("background" | "overlay")。未指定なら None (=background 扱い)。
    image_mode: Option<String>,
    /// イベント CG の保持 ("show" = 消すまで / "hide" = 消す)。省略はそのターンだけ (従来)。
    image_hold: Option<String>,
    /// 発火時の SE の**アセット ID** (解決は各クライアントが `resolve_asset_path` → one-shot 再生)。無ければ None。
    sound: Option<String>,
}

/// あらすじ 1 章の view (spec 10)。リスト key は upto_turn (title は表示専用)。
#[derive(Serialize, Clone)]
struct SynopsisView {
    upto_turn: u32,
    title: String,
    text: String,
}

/// 「最近の出来事」の 1 行 (未圧縮 chronicle の要約。あらすじタブの下段)。
#[derive(Serialize, Clone)]
struct LogLineView {
    turn: u32,
    summary: String,
}

fn synopsis_view(e: &harness::SynopsisEntry) -> SynopsisView {
    SynopsisView { upto_turn: e.upto_turn, title: e.title.clone(), text: normalize(&e.text) }
}
fn log_line_view(l: &TurnLog) -> LogLineView {
    LogLineView { turn: l.turn, summary: normalize(&l.summary) }
}

/// 開幕 view (new_game の戻り)。
#[derive(Serialize)]
struct GameView {
    title: String,
    location: String,
    description: String,
    state: StateView,
    /// 背景画像の**アセット ID** (持続中のイベント CG があればそれ、無ければ現在地の背景。
    /// 解決は各クライアントが `resolve_asset_path`)。無ければ None。
    background: Option<String>,
    /// 現在地のループ BGM の**アセット ID** (解決は各クライアントが `resolve_asset_path` → <audio loop>)。無ければ None。
    bgm: Option<String>,
    /// 現在地に居る NPC (顔アイコン行)。
    present_characters: Vec<CharacterView>,
    /// 登場人物の一覧 (spec 35 Phase D のキャラ別の声の割り当て UI の素)。
    cast: Vec<CharacterView>,
    /// オートセーブから再開したときの再開情報 (spec 07 Phase C)。新規開始なら None。
    resumed: Option<ResumeView>,
    /// scenario の lint (非 fatal な作者向け警告。死んだ flag_hint 等)。開幕ログに ⚠ で出す。
    warnings: Vec<String>,
    /// あらすじ全量 (spec 10)。新規開始は空、再開はセーブから復元。以後は TurnView の差分で伸びる。
    synopsis: Vec<SynopsisView>,
    /// 「最近の出来事」= 未圧縮 chronicle の 1 行要約列 (再開時の初期表示。以後は差分で伸びる)。
    recent_log: Vec<LogLineView>,
    /// マップ (spec 15) — 訪問済み+1歩先の有向グラフ。
    map: MapView,
    /// 決断待ちの判定 (spec 18 Phase B)。再開時にセーブから復元される (決断はセーブを跨いで生きる)。
    decision: Option<DecisionView>,
    /// 進行中の対決 (spec 18 Phase C)。再開時にセーブから復元される。
    contest: Option<ContestView>,
    /// 既成事実全量 (spec 20)。新規開始は空、再開はセーブから復元。
    facts: Vec<FactView>,
    /// 既成事実のユーザー権限 (spec 20): "open" | "locked"。frontend は locked でタブごと隠す。
    facts_policy: String,
}

/// [`gm_core::FactsPolicy`] を frontend 向けの文字列へ。
fn facts_policy_str(p: gm_core::FactsPolicy) -> String {
    match p {
        gm_core::FactsPolicy::Open => "open",
        gm_core::FactsPolicy::Locked => "locked",
    }
    .to_string()
}

/// 既成事実の 1 行 (spec 20)。frontend の既成事実タブと 📝 ログ行の素材。
#[derive(Serialize, Clone)]
struct FactView {
    id: u64,
    /// "gm" | "user" (UI バッジ)。
    origin: String,
    text: String,
    turn: u32,
    score: u32,
}

fn fact_views(list: &[harness::FactEntry]) -> Vec<FactView> {
    // 並びはスコア降順 (同点 id 昇順) = LLM 注入と同じ (見え方を一致させる)。
    harness::sorted_for_display(list)
        .into_iter()
        .map(|m| FactView {
            id: m.id,
            origin: match m.origin {
                harness::FactOrigin::Gm => "gm".into(),
                harness::FactOrigin::User => "user".into(),
            },
            text: m.text.clone(),
            turn: m.turn,
            score: m.score,
        })
        .collect()
}

/// scenario の lint を作者向けの表示文にする。**文面の正本は harness**
/// (`play lint` と同じ受け手＝作者に、同じ言葉で伝えるため。片方だけ直すと必ずずれる)。
fn scenario_warnings(scenario: &Scenario) -> Vec<String> {
    harness::scenario_lint_messages(scenario)
}

/// セーブから再開したときに frontend が開幕ログへ出す情報。
#[derive(Serialize)]
struct ResumeView {
    /// 再開時点のターン数。
    turn: u32,
    /// 前回までの語り (継続文脈のスナップショット。ログに「前回のあらすじ」として出す)。
    last_narration: String,
    /// 版不一致などの警告 (拒否はしない — content の軽微な修正でセーブを殺さない)。
    warnings: Vec<String>,
    /// 終幕後のセーブなら生成済みのエピローグ (spec 11、2026-09-19)。「前回までの語り」の後に出す。
    epilogue: Option<String>,
}

/// 1 ターンの結果 view (play_turn の戻り)。
#[derive(Serialize)]
struct TurnView {
    /// 受理されたか (false なら却下されつづけた)。
    accepted: bool,
    /// 表示用の平らな語り (spec 35 の `plain`)。ログ書き出し・読み上げ (Phase D まで) が読む。
    narration: String,
    /// 話者を解決した段 (spec 35 Phase C)。frontend は空でなければ吹き出しで描く。却下ターンは空。
    segments: Vec<SegmentView>,
    rolls: Vec<RollView>,
    checks: Vec<CheckView>,
    /// 可変量ダイス (roll_stat) の監査記録 (spec 16)。
    stat_rolls: Vec<StatRollView>,
    beats: Vec<BeatView>,
    attempts: u32,
    /// 却下時の理由 (session.lang で localize 済み)。
    reasons: Vec<String>,
    /// 受理されたが、それまでに却下された各試行の理由 (試行順・localize 済み)。空なら一発合格。
    /// 「なぜ筋を通すのに N 回かかったか」を author に見せる (Grok 等で却下が多い時の診断)。
    retries: Vec<Vec<String>>,
    state: StateView,
    goal_reached: bool,
    /// 到達した名前付き goal の id (複数 goal のどれに達したか)。単一 goal/未到達なら None。
    goal_id: Option<String>,
    /// 到達 goal の表示名 (authored title)。空/未到達なら None (frontend は id へフォールバック)。
    goal_title: Option<String>,
    /// 到達 goal の結末ナレーション (authored)。空/未到達なら None。
    goal_narration: Option<String>,
    /// 背景画像の**アセット ID** (持続中のイベント CG があればそれ、無ければ現在地の背景。
    /// 解決は各クライアントが `resolve_asset_path`)。無ければ None。
    background: Option<String>,
    /// 現在地のループ BGM の**アセット ID** (解決は各クライアントが `resolve_asset_path` → <audio loop>)。無ければ None。
    bgm: Option<String>,
    /// 現在地に居る NPC (顔アイコン行)。
    present_characters: Vec<CharacterView>,
    /// campaign で次モジュールへ遷移したとき、遷移先モジュールの開幕情報。単発/未遷移なら None。
    /// このとき state/background/present_characters は**遷移先**を指す (goal_* は遷移元の結末)。
    transition: Option<TransitionView>,
    /// プロンプトキャッシュの健全性 (このセッションの累計)。frontend が連続 miss を検知して
    /// 「キャッシュ経路が壊れているかも」を警告する (#44/#45 — 漏出は usage が一次ソース)。
    cache: CacheStat,
    /// このターンで確定したあらすじ章の**追記差分** (spec 10)。append-only ゆえ frontend は
    /// push するだけ。通常 0〜1 件 (凍結リトライの強制消化と遷移圧縮が重なると 2 件)。
    new_synopsis: Vec<SynopsisView>,
    /// このターンで chronicle に積まれた行の差分 (「最近の出来事」用。通常 1 件、遷移ターンは
    /// 章替わりマーカー込みで 2 件、却下ターンは 0 件)。
    new_log: Vec<LogLineView>,
    /// エピローグ本文 (spec 11)。到達 goal に epilogue_prompt があり終端 (遷移しない) の
    /// 受理ターンだけ Some。生成失敗時は None (結末文 + バナーの従来表示 = フォールバック)。
    epilogue: Option<String>,
    /// 既成事実 (spec 20): 全量スナップショット。**GM は書かない**ので、ターン処理では
    /// 常に None (変えるのはユーザー編集コマンドだけ)。将来ターン中に変わる経路が
    /// 生えたときのために Option のまま残す。
    facts: Option<Vec<FactView>>,
    /// 既成事実のユーザー権限 (spec 20 Phase E)。campaign 遷移で盤面が変われば追従する。
    facts_policy: String,
    /// マップ (spec 15) — 訪問済み+1歩先の有向グラフ。移動/遷移で変わるので毎ターン返す
    /// (却下ターンは state 不変ゆえ現状スナップショット)。
    map: MapView,
    /// 決断待ちの判定 (spec 18 Phase B)。Some の間、frontend は開帳後に決断パネルを出し、
    /// resolve_dice_decision が確定するまで入力を締める。
    decision: Option<DecisionView>,
    /// 進行中の対決 (spec 18 Phase C)。Some の間、frontend は ⚔ パネルを出し入力を締める。
    contest: Option<ContestView>,
    /// 語りの事後検査 (spec 32 Phase A)。**開発者モードかつ Jev の鍵が在るときだけ** Some。
    /// Phase A は観測だけ — 却下もしないし GM へ還流もしない。
    consistency: Option<ConsistencyView>,
}

/// 語りの一貫性検査の結果 (spec 32 Phase A)。
#[derive(Serialize)]
struct ConsistencyView {
    /// スコアの高い順。閾値を超えなかった軸も**全部載せる** — Phase A の目的は
    /// ベースライン (発生率と分布) の測定なので、閾値以下こそ見たい。
    findings: Vec<ConsistencyFindingView>,
    /// 判定に使ったモデル版 (例 `jev-1.13.0`)。
    model: String,
}

/// 1 軸の判定。
#[derive(Serialize)]
struct ConsistencyFindingView {
    /// 人が読む軸名 (「不在者の発話」等)。
    axis: String,
    /// 機械可読な質問 id (秘匿は `secret:{entity}`)。
    question_id: String,
    score: f64,
    /// 閾値を超えたか。**Phase A では印であって却下条件ではない。**
    flagged: bool,
    /// 還流に乗せてよいか。秘匿は false (示唆でも漏れるので二値で切れない)。
    advisory: bool,
}

/// campaign のモジュール遷移 (前モジュールの goal 到達 → 次モジュールへ state を糸通しして差し替え)。
#[derive(Serialize)]
struct TransitionView {
    /// 遷移先モジュールのタイトル。
    module_title: String,
    /// 遷移先の開始ロケーション id。
    location: String,
    /// 遷移先の開幕描写。
    description: String,
}

/// 現在地の背景画像の**アセット ID** (spec 23 Phase A: DTO は絶対パスでなく ID を運ぶ)。
/// gm_core の不透明 ID をそのまま通す。解決は各クライアントが `resolve_asset_path`
/// command + convertFileSrc で行う (ゲストは自分のローカルパッケージで解決する契約)。
fn background_for(scenario: &Scenario, state: &GameState) -> Option<String> {
    scenario.location(&state.location)?.image.clone()
}

/// **実効背景** = 持続中のイベント CG があればそれ、無ければ現在地の背景 (2026-07-28)。
///
/// 瞬間 CG (`image_hold` 省略) は提示層が発火ターンだけ被せる派生値なのでここには来ない —
/// ここが返すのは「次のターンにも残っているべき背景」。
fn effective_background(sess: &GameSession) -> Option<String> {
    sess.sustained_cg
        .clone()
        .or_else(|| background_for(&sess.scenario, &sess.state))
}

/// 発火ビート列を順に畳んで、持続 CG の次の値を決める (**純粋**・PoC 対象)。
///
/// `show` = その CG を出したまま保持 / `hide` = 消す。`hide` に `image` が併記されていれば
/// **表示中のものと一致するときだけ**消す (別の CG に差し替わった後の取り消しが暴発しない)。
/// authored 順に畳むので、同じ settle で show→hide と書けば最後が勝つ (決定論)。
fn resolve_sustained_cg(current: Option<String>, beats: &[FiredBeat]) -> Option<String> {
    let mut cg = current;
    for b in beats {
        match b.image_hold {
            Some(ImageHold::Show) => {
                if let Some(id) = &b.image {
                    cg = Some(id.clone());
                }
            }
            Some(ImageHold::Hide) => match (&b.image, &cg) {
                (Some(id), Some(now)) if id != now => {} // 別の CG に差し替わった後の取り消しは無視
                _ => cg = None,
            },
            None => {}
        }
    }
    cg
}

/// 現在地のループ BGM の**アセット ID** (audios/)。無ければ None。
fn bgm_for(scenario: &Scenario, state: &GameState) -> Option<String> {
    scenario.location(&state.location)?.bgm.clone()
}

/// 顔アイコン行の 1 キャラ。`icon` はアセット ID (無ければ None → frontend が initials)。
#[derive(Serialize)]
struct CharacterView {
    id: String,
    name: String,
    icon: Option<String>,
}

/// 語りの 1 段 (spec 35 Phase C)。frontend の吹き出しと読み上げの素。
///
/// - 地の文: `speaker` None・`name` 空・`icon` None
/// - 台詞 (登場人物): `speaker` = entity id・`name` = 表示名 (空なら id)・`icon` = アセット ID
/// - 台詞 (名もない人物): `speaker` None・`name` = ラベル・`icon` None
///
/// 名前とアイコンは scenario から引く。**この場にいる人の一覧からは引かない** — 適用後に退場した
/// 人の台詞もありうる (照合は開始時 ∪ 適用後の顔ぶれで通している)。
#[derive(Serialize, Debug, PartialEq)]
struct SegmentView {
    speaker: Option<String>,
    name: String,
    icon: Option<String>,
    text: String,
}

fn segment_views(scenario: &Scenario, segments: &[gm_core::ResolvedSegment], lang: Lang) -> Vec<SegmentView> {
    segments
        .iter()
        .map(|seg| {
            let text = normalize(&seg.text);
            match &seg.speaker {
                None => SegmentView { speaker: None, name: String::new(), icon: None, text },
                Some(gm_core::Speaker::Extra(label)) => {
                    SegmentView { speaker: None, name: label.clone(), icon: None, text }
                }
                // 主人公の台詞 (単騎では通す = 2026-10-16) は主人公の名前と顔アイコンで出す。
                // 登場人物の表には居ないので、引くと名前が `player`・アイコン無しになる。
                Some(gm_core::Speaker::Entity(id)) if id == PLAYER => {
                    let name = scenario.protagonist.name.trim();
                    let name = if !name.is_empty() {
                        name
                    } else if lang == Lang::En {
                        "You"
                    } else {
                        "あなた"
                    };
                    SegmentView {
                        speaker: Some(id.clone()),
                        name: name.to_string(),
                        icon: scenario.protagonist.icon.clone(),
                        text,
                    }
                }
                Some(gm_core::Speaker::Entity(id)) => {
                    let def = scenario.characters.get(id);
                    let name = def.map(|d| d.name.trim()).filter(|n| !n.is_empty()).unwrap_or(id);
                    SegmentView {
                        speaker: Some(id.clone()),
                        name: name.to_string(),
                        icon: def.and_then(|d| d.icon.clone()),
                        text,
                    }
                }
            }
        })
        .collect()
}

/// 登場人物の一覧 (spec 35 Phase D: キャラ別の声の割り当て UI の素)。宣言順でなく id 順で安定。
fn cast_view(scenario: &Scenario) -> Vec<CharacterView> {
    scenario
        .characters
        .iter()
        .map(|(id, def)| CharacterView {
            id: id.clone(),
            name: if def.name.trim().is_empty() { id.clone() } else { def.name.clone() },
            icon: def.icon.clone(),
        })
        .collect()
}

/// 現在地に「いる」キャラを顔アイコン行用に列挙する (presence)。
/// 先頭に主人公 (player) を常に置き、続けて現在地の NPC (`present` が非空ならそれ、空なら全 characters)。
fn present_characters(scenario: &Scenario, state: &GameState) -> Vec<CharacterView> {
    let resolve_icon = |icon: &Option<String>| -> Option<String> { icon.clone() };
    // 主人公は常にこの場に居る。名前は protagonist.name (無ければ "あなた")。
    let player_name = if scenario.protagonist.name.trim().is_empty() {
        "あなた".to_string()
    } else {
        scenario.protagonist.name.clone()
    };
    let mut out = vec![CharacterView {
        id: PLAYER.to_string(),
        name: player_name,
        icon: resolve_icon(&scenario.protagonist.icon),
    }];
    // 現在地の実効 NPC presence (場所ベース ± present_overrides、spec 04)。トリガーで登場/退場した結果を反映。
    for id in scenario.present_at(state) {
        if let Some(def) = scenario.characters.get(&id) {
            out.push(CharacterView {
                id: id.clone(),
                name: if def.name.is_empty() { id.clone() } else { def.name.clone() },
                icon: resolve_icon(&def.icon),
            });
        }
    }
    out
}

/// 到達した名前付き goal の (id, 表示名, 結末ナレーション) を view 用に取り出す。
fn goal_view(
    state: &GameState,
    scenario: &Scenario,
) -> (Option<String>, Option<String>, Option<String>) {
    match scenario.reached_goal(state) {
        Some(g) => (
            Some(g.id.clone()),
            (!g.title.trim().is_empty()).then(|| g.title.clone()),
            (!g.narration.trim().is_empty()).then(|| normalize(&g.narration)),
        ),
        None => (None, None, None),
    }
}

// =============================================================================
// マップ (spec 15) — 訪問済み+1歩先の有向グラフ (engine 無改修の派生表示)
// =============================================================================

/// マップの 1 ノード (ロケーション)。`visited=false` は frontier (未踏の1歩先)。
/// **名前は未踏でも出す** (2026-09-09 ユーザー決定 — リスト表示では「行ける場所が在る」ことを
/// 示すのが主目的で、名前が「？」だと何が在るのか分からない)。**中身 (description/image) は
/// 伏せたまま** = 名前は道しるべ、説明はその場所の内容そのものでネタバレの重さが違う。
#[derive(Serialize)]
struct MapNode {
    id: String,
    /// 表示名 (Location.title、空なら frontend が id へフォールバック)。**未踏でも出す**。
    title: String,
    /// 場所の説明 (クリックで詳細に出す)。frontier は空 = 中身は伏せる (未踏)。
    description: String,
    /// 場所の画像の**アセット ID** (Location.image。解決は各クライアントが `resolve_asset_path`)。
    /// visited かつ Location.image があるときのみ。frontier は None。
    image: Option<String>,
    /// 現在地か。
    current: bool,
    /// 訪問済みか (false = frontier = 未踏の1歩先。frontend は名前を薄く描く)。
    visited: bool,
}

/// マップの 1 辺 (有向の出口)。`locked=true` は gate 未達 (🔒・今は通れない)。
#[derive(Serialize)]
struct MapEdge {
    from: String,
    to: String,
    locked: bool,
}

/// 右ペインのマップ view (spec 15)。
#[derive(Serialize)]
struct MapView {
    nodes: Vec<MapNode>,
    edges: Vec<MapEdge>,
}

/// 訪問済み + その1歩先だけを描く有向グラフを組む (可視範囲=霧、ユーザー確定)。
/// **engine 無改修の派生**: `Scenario.exits` (グラフ) + `GameState` (現在地・Gate::eval) +
/// chronicle (`TurnLog.location`=訪問済み) から導く。訪問済みは history 由来ゆえ正本に
/// `visited` を足さない。gate 評価は既存 `Gate::eval`。
///
/// - visited = {start, 現在地} ∪ {history の location}、現 scenario の location に限定
///   (campaign 遷移で前モジュールの location が history に残るのを除外)。
/// - frontier = visited の各出口先 (1歩先・**未訪問でも名前を出す**・中身は伏せる)。奥は霧。
/// - edges = visited ノードの exits のみ (frontier からの辺は描かない = その先は霧)。
fn map_view(scenario: &Scenario, state: &GameState, history: &[TurnLog]) -> MapView {
    use std::collections::BTreeSet;
    // 訪問済み: 現 scenario に実在する location のみ採る (幻ノード・他モジュールを除外)。
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mark = |id: &str, set: &mut BTreeSet<String>| {
        if scenario.location(id).is_some() {
            set.insert(id.to_string());
        }
    };
    mark(&scenario.start, &mut visited);
    mark(&state.location, &mut visited);
    for log in history {
        if !log.location.is_empty() {
            mark(&log.location, &mut visited);
        }
    }
    // visited から出る辺を集め、行き先の未訪問を frontier (1歩先) に積む。
    let mut frontier: BTreeSet<String> = BTreeSet::new();
    let mut edges: Vec<MapEdge> = Vec::new();
    for from in &visited {
        let Some(loc) = scenario.location(from) else { continue };
        for exit in &loc.exits {
            // 行き先が現 scenario に無いなら描かない (幻ノードを作らない)。
            if scenario.location(&exit.to).is_none() {
                continue;
            }
            if !visited.contains(&exit.to) {
                frontier.insert(exit.to.clone());
            }
            edges.push(MapEdge {
                from: from.clone(),
                to: exit.to.clone(),
                locked: !exit.gate.eval(state, scenario),
            });
        }
    }
    // ノード = visited ∪ frontier (両者は互いに素)。決定論順 (visited→frontier、各キー昇順)。
    // **名前は未踏でも載せ、中身 (説明・画像) は訪問済みだけ** (2026-09-09 ユーザー決定)。
    // 霧の境界は変わらない — 2 歩以上先はそもそも nodes に入らない。ここで開けたのは
    // 「隣に何という場所が在るか」だけで、「そこに何が在るか」は依然として伏せている。
    let node = |id: &String, is_visited: bool| {
        let loc = scenario.location(id);
        let title = loc
            .map(|l| if l.title.is_empty() { id.clone() } else { l.title.clone() })
            .unwrap_or_else(|| id.clone());
        let (description, image) = if is_visited {
            (
                loc.map(|l| normalize(&l.description)).unwrap_or_default(),
                // spec 23 Phase A: アセット ID をそのまま運ぶ (解決は frontend)。
                loc.and_then(|l| l.image.clone()),
            )
        } else {
            (String::new(), None)
        };
        MapNode {
            id: id.clone(),
            title,
            description,
            image,
            current: *id == state.location,
            visited: is_visited,
        }
    };
    let nodes = visited
        .iter()
        .map(|id| node(id, true))
        .chain(frontier.iter().map(|id| node(id, false)))
        .collect();
    MapView { nodes, edges }
}

// =============================================================================
// session (backend が握る可変の真実。sled のような排他資源ではないので manage 可)
// =============================================================================

impl GameSession {
    /// 直前 1 ターンの**表示用**の語り (挿絵のプロンプト書き・エピローグ・セーブの `last_narration` が読む)。
    /// spec 35: `recent_narrations` は GM へ還流する書式 (台詞に id つき) なので、表示用は別に持つ。
    fn last_narration(&self) -> &str {
        &self.last_display
    }

    /// 直前の語りに決断・対決の結末を継ぎ足す (GM 向けと表示用の両方)。
    fn extend_last_narration(&mut self, beats: &[String], checks: &[CheckOutcome]) {
        harness::extend_last_narration(&mut self.recent_narrations, beats, checks);
        let mut shown = vec![std::mem::take(&mut self.last_display)];
        harness::extend_last_narration(&mut shown, beats, checks);
        self.last_display = shown.pop().unwrap_or_default();
    }
}

struct GameSession {
    /// このプレイスルーの識別子 (spec 32)。**`turn` は新規ゲームでリセットされる**ので、
    /// consistency.jsonl を後から読むとき `turn` だけでは別セッションの行が混ざる
    /// (2026-09-21 の実データで 43 行が 4 セッション混在だった = 分母が数えられない)。
    /// 開始時刻の unix ミリ秒。セーブには入れない (再開のたびに新しい観測とみなす)。
    session_id: String,
    state: GameState,
    scenario: Scenario,
    lore: LoreStore,
    client: LlmClient,
    /// 直前ターンの発火で recall された伏線。次ターンの語りに注入する (memoria_bridge)。
    pending_lore: Vec<MemoryFragment>,
    /// 直前ターンの技能判定の結果。次ターンの語りに還流する。
    pending_checks: Vec<CheckOutcome>,
    /// 直前 K ターンの語り (古い順・末尾が直前)。次ターンに「続く情景」として渡し、既出描写の
    /// 繰り返しを防ぐ (継続性)。K は設定 (`LOREKEEL_RECENT_TURNS`、2026-09-13)。
    recent_narrations: Vec<String>,
    /// 直前 1 ターンの表示用の語り (spec 35 の `plain` + ビート)。セーブの `last_narration`。
    last_display: String,
    /// 経緯ログ (chronicle)。GM の summary を蓄積し「これまでの経緯」として還流する (中期記憶)。
    history: Vec<TurnLog>,
    lang: Lang,
    /// パッケージのフォルダ (アセット解決の起点)。`images/{id}` 等をここから解決する。
    package_root: PathBuf,
    /// campaign-entry パッケージなら地図 (モジュール接続トポロジ)。単発シナリオなら None。
    campaign: Option<Campaign>,
    /// 現在のモジュール id (campaign 時のみ意味を持つ)。advance の `from`。
    current_module: ModuleId,
    /// campaign の場所フラグ記憶 (spec 02)。再訪したモジュールで persistent フラグを復元する。
    campaign_memory: CampaignMemory,
    /// package manifest (campaign 前進で遷移先モジュールへ player/globals/world を継承させるのに要る)。
    manifest: PackageManifest,
    /// オートセーブの書き先 (app data dir。解決不能なら None = セーブ無効で続行)。spec 07 Phase C。
    save_path: Option<PathBuf>,
    /// 起動時に指定されたパッケージパス (SessionSave.content に刻む再ロード参照)。
    package_path: String,
    /// あらすじ (spec 10)。圧縮済み章 + 遷移契機の凍結リトライ範囲。セーブ対象。
    synopsis: Synopsis,
    /// 持続中のイベント CG (画像 ID)。`image_hold: show` で立ち `hide` で消える (2026-07-28)。
    /// 提示層の状態だが、セーブしないと再開で背景だけ巻き戻るのでセーブ対象。
    sustained_cg: Option<String>,
    /// 生成済みのエピローグ (spec 11、2026-09-19 からセーブ対象)。終幕のターンで生成に
    /// 成功したときだけ埋まり、再開・スロットのロードで読み返せる。GM には還流しない。
    epilogue: Option<String>,
    /// あらすじ要約用の専用 client (SUMMARY_LLM_*)。None なら GM の client を共用。
    summarizer: Option<LlmClient>,
    /// 既成事実 (spec 20)。正本の外の覚え書き。セーブ対象、campaign 遷移でも持ち越す。
    facts: Vec<harness::FactEntry>,
    /// 卓の参加者 (spec 23 Phase B)。空 = 単騎 (従来どおり)。**セッション中は不変・
    /// セーブ非対象** (卓は揮発 — 再開時はホストが join フローで張り直す。契約 participants)。
    participants: Vec<Participant>,
    /// ホスト自身の peer_id (participants の 1 行)。ホストの画面に出す view の viewer 解決に
    /// 使う。ホスト=player 固定 (2026-07-24 決定 3 改訂) ゆえ実効的に viewer は常に主人公だが、
    /// 解決経路は host_peer→entity の一般形のまま (単騎の None も主人公に落ちる)。
    host_peer: Option<String>,
    /// 入力窓 (spec 23 決定 4)。peer_id → 提出済みの行動文。締切 (三系統ともホスト frontend が
    /// 判断) で play_party_turn が束ねて消費する。未提出者は「黙っている」で合成される。
    pending_inputs: std::collections::BTreeMap<String, String>,
    /// ダイス開帳の順序カウンタ (spec 23 Phase B で spec 18 の frontend ローカル状態から昇格)。
    /// ホストが順序づけの正 — 単騎でも同じ経路 (reveal_next command) を通す。
    reveal: RevealView,
    /// spec 24: 場面の世代。新しいゲーム / ロード / campaign 遷移で進む。画像生成は非同期
    /// (OpenAI high で 60〜90 秒・ComfyUI は分単位) なので、発行時の世代を持って走り、
    /// 完了時に一致しなければ**古い場面の絵を新場面に敷かず破棄**する (契約 volatility)。
    scene_seq: u64,
    /// spec 24: 直近に生成した挿絵の原本 (mime, bytes)。保存 command がこれを書く (frontend から
    /// 1MB を送り返さない)。1 枚分だけ・差し替えで捨てる・セーブには入れない (揮発)。
    last_image: Option<(String, Vec<u8>)>,
}

/// spec 24: 場面世代の発番 (プロセス内で単調)。GameSession の構築と campaign 遷移で進める。
fn next_scene_seq() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(1);
    SEQ.fetch_add(1, Ordering::Relaxed)
}

/// new_game 前は None。
type SharedSession = Mutex<Option<GameSession>>;

/// spec 30 Phase B/C: 利用量の app 側の置き場 = **sink そのもの**。全イベント (LLM は client の
/// 記録点、画像は `generate_image`) がここへ来て、①役割別に累計 ②jsonl へ 1 イベント 1 行追記する。
/// client 内の `LlmLedger` は GM のスナップショットとして残るが、editor / image_prompt の client は
/// 呼び出しごとに生成・破棄されるので、**役割別の累計は client の外 (ここ) にしか置けない**。
/// セッション単位・揮発 (`new_game` / `restore_session` でリセット。jsonl は追記なので消えない)。
/// std の Mutex = 記録は同期で await を跨がない。
#[derive(Default)]
struct UsageState {
    inner: std::sync::Arc<UsageInner>,
}

#[derive(Default)]
struct UsageInner {
    llm: std::sync::Mutex<std::collections::BTreeMap<String, RoleUsage>>,
    image: std::sync::Mutex<ImageLedger>,
    /// jsonl の置き場 (`app_data/logs/usage.jsonl` 固定、setup で入る)。None なら書かない (テスト)。
    log_path: std::sync::Mutex<Option<PathBuf>>,
}

#[derive(Clone, Default, Serialize)]
struct RoleUsage {
    /// 最後に見たモデル id (役割の client はセッション内で 1 モデル)。
    model_id: String,
    ledger: LlmLedger,
}

/// `usage_snapshot` の返り (契約 `UsageMeter.display`)。
#[derive(Serialize)]
struct UsageSnapshotView {
    llm: Vec<RoleUsageView>,
    /// 全役割の `absorb` (タイトルバーのバッジ hover)。
    total: LlmLedger,
    image: ImageLedger,
}

#[derive(Serialize)]
struct RoleUsageView {
    role: String,
    model_id: String,
    ledger: LlmLedger,
}

impl UsageInner {
    /// 1 イベントを累計へ足し、jsonl へ 1 行追記する。ロックは累計の更新の間だけ。
    fn ingest(&self, e: &UsageEvent) {
        match e {
            UsageEvent::Llm { role, model_id, usage } => {
                if let Ok(mut g) = self.llm.lock() {
                    let r = g.entry(role.clone()).or_default();
                    r.model_id = model_id.clone();
                    r.ledger.record(usage);
                }
            }
            UsageEvent::Image { count, prompt_tokens, completion_tokens, elapsed_sec, .. } => {
                if let Ok(mut g) = self.image.lock() {
                    g.record(*count, *prompt_tokens, *completion_tokens, *elapsed_sec);
                }
            }
            UsageEvent::Search { .. } => {} // 予約 (v1 では来ない)
        }
        let path = self.log_path.lock().ok().and_then(|g| g.clone());
        if let Some(path) = path {
            if let Err(err) = append_usage_line(&path, e) {
                // 計器の失敗でプレイを止めない。ただし黙らない (failures #98 の棚卸しと同じ線 —
                // 毎イベント出るので、ここは stderr で足りる: 直せる人は dev で見る)。
                eprintln!("[usage] jsonl の追記に失敗: {err}");
            }
        }
    }
}

/// `LoggedUsageEvent` を 1 行追記する (spec 30 決定 2)。時刻はここで打つ (unix ミリ秒)。
fn append_usage_line(path: &Path, e: &UsageEvent) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let t_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let row = LoggedUsageEvent { t_ms, event: e.clone() };
    let mut line = serde_json::to_string(&row).map_err(std::io::Error::other)?;
    line.push('\n');
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    f.write_all(line.as_bytes())
}

impl UsageState {
    /// client に配る受け口 (1 本を全 client で共有)。
    fn sink(&self) -> UsageSink {
        let inner = self.inner.clone();
        std::sync::Arc::new(move |e: &UsageEvent| inner.ingest(e))
    }

    fn set_log_path(&self, p: PathBuf) {
        if let Ok(mut g) = self.inner.log_path.lock() {
            *g = Some(p);
        }
    }

    /// 新セッション: 累計だけ消す (jsonl と置き場は残る)。
    fn reset_session(&self) {
        if let Ok(mut g) = self.inner.llm.lock() {
            g.clear();
        }
        if let Ok(mut g) = self.inner.image.lock() {
            *g = ImageLedger::default();
        }
    }

    /// 1 枚ぶんを `Image` イベントとして流す。世代不一致で絵を捨てる場合でも課金は起きているので、
    /// 呼び出し側は捨てる判定の**前**に記録する。
    fn record_image(&self, provider: &str, u: &image_gen::ImageUsage) {
        self.inner.ingest(&UsageEvent::Image {
            role: "illustration".into(),
            provider: provider.into(),
            count: u.count,
            prompt_tokens: u.prompt_tokens,
            completion_tokens: u.completion_tokens,
            elapsed_sec: Some(u.elapsed_sec),
        });
    }

    fn snapshot(&self) -> UsageSnapshotView {
        let llm: Vec<RoleUsageView> = self
            .inner
            .llm
            .lock()
            .map(|g| {
                g.iter()
                    .map(|(role, r)| RoleUsageView { role: role.clone(), model_id: r.model_id.clone(), ledger: r.ledger.clone() })
                    .collect()
            })
            .unwrap_or_default();
        let mut total = LlmLedger::default();
        for r in &llm {
            total.absorb(&r.ledger);
        }
        let image = self.inner.image.lock().map(|g| g.clone()).unwrap_or_default();
        UsageSnapshotView { llm, total, image }
    }
}

/// このセッションの利用量 (spec 30 Phase C)。設定 > AIモデル タブの表とタイトルバーのバッジ hover。
#[tauri::command]
fn usage_snapshot(usage: tauri::State<'_, UsageState>) -> UsageSnapshotView {
    usage.snapshot()
}

/// ゲスト参加時のアセット解決 root (spec 23)。正本はホスト側 — ゲストの backend は
/// これだけを持つ (session と別に manage する = 遊休 backend の唯一の状態)。
type GuestAssetRoot = Mutex<Option<PathBuf>>;

/// spec 28: 編集モードの編集ルート (`open_editor` が登録)。読み書き command は**相対パス
/// だけ**を受けてここから解決する — 保存の瞬間に選択パッケージが替わっていた、という
/// TOCTOU を構造的に消す (frontend がフルパスを毎回渡す形にしない)。
///
/// **newtype であること (型エイリアス不可)**: Tauri の `manage()` は TypeId をキーに
/// state を引くので、`type X = Mutex<Option<PathBuf>>` だと同型の `GuestAssetRoot` と
/// 衝突して**起動時 panic** ("state for type … is already being managed")。テストは
/// builder を通らないので緑のまま、実機の初回起動だけが落ちる (failures #89)。
struct EditorRoot(Mutex<Option<PathBuf>>);

/// AI 編集 (spec 29) の取り消しフラグ。`edit_assist_cancel` が立て、ループの周回境界で効く
/// (飛行中の 1 呼び出しは完走)。実行開始時に下ろす。newtype なのは EditorRoot と同じ理由 (#89)。
struct EditAssistCancel(std::sync::atomic::AtomicBool);

/// AI 編集の返り (spec 29 B 節)。`text` は作業バッファ (診断 error が残っても差し替える = 決定 9)。
#[derive(Serialize)]
struct EditAssistView {
    text: String,
    changed: bool,
    summary: String,
    calls: Vec<harness::edit_assist::CallLog>,
    diagnostics: Vec<harness::edit_assist::Diag>,
    iterations: u32,
    prompt_tokens: u64,
    completion_tokens: u64,
    cache_read: u64,
    stopped: Option<harness::edit_assist::Stopped>,
    /// 使ったモデル (GM 設定か `EDITOR_LLM_*` か)。
    model: String,
}

/// AI 編集を 1 依頼ぶん回す (spec 29 Phase C)。初期バッファは frontend が渡す (エディタの現在本文、
/// 未保存込み = ディスクから作らない)。LLM はディスクに書かず、返りの `text` を frontend が
/// CodeMirror へ未保存として入れる。進行は `edit-assist-progress` イベント (1 呼び出し 1 行)。
#[tauri::command]
async fn edit_assist_run(
    app: tauri::AppHandle,
    target_rel: String,
    initial_text: String,
    instruction: String,
    editor_root: tauri::State<'_, EditorRoot>,
    cancel: tauri::State<'_, EditAssistCancel>,
) -> Result<EditAssistView, String> {
    use harness::edit_assist as ea;
    use tauri::Emitter;
    let root = {
        let guard = editor_root.0.lock().await;
        guard.clone().ok_or_else(|| "編集モードではありません".to_string())?
    };
    if instruction.trim().is_empty() {
        return Err("指示が空です".into());
    }
    let entries = editor::list_files(&root);
    let Some(kind) = edit_assist::kind_of(&entries, &target_rel) else {
        return Err(format!("`{target_rel}` は編集対象の一覧にありません"));
    };
    let files: Vec<String> = entries.iter().map(|e| e.rel_path.clone()).collect();
    let vocab = editor_vocab::build_vocabulary(&root);
    let req = ea::EditRequest {
        kind: kind.clone(),
        target_rel: target_rel.clone(),
        files: files.clone(),
        keys_table: edit_assist::keys_table(&vocab, &kind),
        ids_table: edit_assist::ids_table(&vocab),
        instruction,
        initial_text: initial_text.clone(),
    };
    let (client, model) = editor_client(&app)?;
    cancel.0.store(false, std::sync::atomic::Ordering::Relaxed);
    let mut session = edit_assist::EditSession::new(&root, &target_rel, &kind, files, &initial_text);
    let messages = ea::build_messages(&req);
    let mut progress = |line: String| {
        let _ = app.emit("edit-assist-progress", line);
    };
    let out = ea::run_edit_loop(&client, messages, ea::tool_specs(), &mut session, &initial_text, &cancel.0, &mut progress)
        .await
        .map_err(|e| e.to_string())?;
    Ok(EditAssistView {
        text: out.text,
        changed: out.changed,
        summary: out.summary,
        calls: out.calls,
        diagnostics: out.diagnostics,
        iterations: out.iterations,
        prompt_tokens: out.prompt_tokens,
        completion_tokens: out.completion_tokens,
        cache_read: out.cache_read,
        stopped: out.stopped,
        model,
    })
}

/// 実行中の AI 編集を取り消す (次の周回境界で止まる)。
#[tauri::command]
async fn edit_assist_cancel(cancel: tauri::State<'_, EditAssistCancel>) -> Result<(), String> {
    cancel.0.store(true, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

/// AI 編集と AI 組み立てのモデル: `EDITOR_LLM_*` があればそれ、無ければ GM の設定
/// (spec 29 決定 10 / spec 38 決定 14)。呼び出しのたびに env を読む = 設定の変更は次の実行から効く。
/// 利用量は spec 30 の `editor` 役に載る。返りの 2 つ目は使うモデル名 (画面に出す)。
fn editor_client(app: &tauri::AppHandle) -> Result<(LlmClient, String), String> {
    let base = LlmConfig::from_env().map_err(|e| e.to_string())?;
    let config = LlmConfig::editor_from_env(&base).map_err(|e| e.to_string())?.unwrap_or(base);
    let model = config.model.clone();
    let client = LlmClient::new(config)
        .map_err(|e| e.to_string())?
        .with_role("editor")
        .with_usage_sink(app.state::<UsageState>().sink());
    Ok((client, model))
}

// =============================================================================
// AI でパッケージを組む (spec 38 Phase C) — 計画 / 組み立て / 適用
// =============================================================================

/// 組み立て (計画と実行) の取り消しフラグ。AI 編集のフラグとは別 (片方を止めて他方を止めない)。
/// newtype なのは EditorRoot と同じ理由 (#89)。
struct BuildCancel(std::sync::atomic::AtomicBool);

/// 実行から適用までの変更セット (一度に 1 つ)。
struct BuildJobState(Mutex<Option<build_job::BuildJob>>);

/// 費用の確認の答えを待つ受け口 (spec 38「費用の上限」、一度に 1 つ)。
struct BuildBudgetReply(build_job::BudgetReplySlot);

/// 計画と組み立ては一度に 1 つ (どちらも LLM を回し、組み立ては一時フォルダを作る)。
static BUILDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 組み立て中フラグの RAII ガード (どの return でも必ず降りる — UpdateGuard と同型)。
struct BuildGuard;
impl BuildGuard {
    fn acquire() -> Result<Self, String> {
        BUILDING
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .map(|_| BuildGuard)
            .map_err(|_| "別の組み立てが進行中です".to_string())
    }
}
impl Drop for BuildGuard {
    fn drop(&mut self) {
        BUILDING.store(false, std::sync::atomic::Ordering::Release);
    }
}

/// 組み立ての共通の入口検査: 卓の最中でない・依頼が空でない・編集モードである。返りは編集ルート。
async fn build_preflight(
    session: &SharedSession,
    editor_root: &EditorRoot,
    request: &str,
) -> Result<PathBuf, String> {
    if table_is_active(session).await {
        return Err("卓の最中は組み立てられません".into());
    }
    if request.trim().is_empty() {
        return Err("依頼が空です".into());
    }
    editor_root.0.lock().await.clone().ok_or_else(|| "編集モードではありません".to_string())
}

/// 組み立ての記録を `app_data/logs/build.jsonl` へ 1 行追記する (2026-11-24)。置き場は `usage.jsonl`
/// と同じく固定 (会話ログの保存先設定には従わせない)。失敗は組み立てを止めない。
fn write_build_log(app: &tauri::AppHandle, entry: &build_job::BuildLog) {
    let Some(path) = default_log_dir(app).map(|d| d.join("build.jsonl")) else {
        return;
    };
    if let Err(e) = build_job::append_build_log(&path, entry) {
        eprintln!("[build] build.jsonl の追記に失敗: {e}");
    }
}

/// `build_plan` の返り。`rejected` は最初の計画が受け付けられなかった理由 (立て直して通った
/// ときだけ中身がある — 画面で「立て直しました」を言う材料)。
#[derive(Serialize)]
struct BuildPlanView {
    items: Vec<harness::package_build::PlanItem>,
    rejected: Vec<String>,
    model: String,
}

/// 計画を立てる (spec 38 決定 2・3)。ディスクには触れない — 計画は作者が画面で直してから
/// `build_run` に渡す。一覧と id 表は今の編集ルートから。
#[tauri::command]
async fn build_plan(
    app: tauri::AppHandle,
    request: String,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<BuildPlanView, String> {
    let root = build_preflight(&session, &editor_root, &request).await?;
    let _guard = BuildGuard::acquire()?;
    let existing: Vec<String> = editor::list_files(&root).into_iter().map(|e| e.rel_path).collect();
    let ids = edit_assist::ids_table(&editor_vocab::build_vocabulary(&root));
    let (client, model) = editor_client(&app)?;
    let t0 = std::time::Instant::now();
    let result = harness::package_build::make_plan(&client, &request, &existing, &ids).await;
    let (items, rejected, error) = match &result {
        Ok(p) => (p.items.clone(), p.rejected.clone(), None),
        Err(e) => (vec![], vec![], Some(e.to_string())),
    };
    write_build_log(
        &app,
        &build_job::BuildLog::Plan {
            root: root.display().to_string(),
            model_id: model.clone(),
            request: request.clone(),
            items,
            rejected,
            strict: client.strict_active(),
            usage: client.usage_ledger(),
            elapsed_ms: t0.elapsed().as_millis() as u64,
            error,
        },
    );
    let planned = result.map_err(|e| e.to_string())?;
    Ok(BuildPlanView { items: planned.items, rejected: planned.rejected, model })
}

/// 組み立てる (spec 38 決定 4〜8・12)。計画 (作者が直したもの) は harness が検め直す。
/// 一時フォルダは `app_data/build_staging/run_*` に作り、結果は変更セットとして持つ — **ディスク
/// には書かない** (書くのは `build_apply`)。進行は `edit-build-progress` イベント (1 行ずつ、
/// ファイルの切り替わりは `▶ path (新規|変更)`)。前の変更セットはここで捨てる (一度に 1 つ)。
///
/// 費用の上限 (spec 38「費用の上限」): 累計 (入力 + 出力) が `budget` の幅に届くたびに
/// `edit-build-budget` イベント (`BudgetReached`) を出し、`build_budget_reply` の答えを待つ。
/// `budget` = 0 は既定 ([`harness::package_build::DEFAULT_BUILD_BUDGET`])。
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn build_run(
    app: tauri::AppHandle,
    request: String,
    plan: Vec<harness::package_build::PlanItem>,
    budget: u64,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
    job: tauri::State<'_, BuildJobState>,
    cancel: tauri::State<'_, BuildCancel>,
    reply: tauri::State<'_, BuildBudgetReply>,
) -> Result<build_job::BuildView, String> {
    use tauri::Emitter;
    let root = build_preflight(&session, &editor_root, &request).await?;
    let _guard = BuildGuard::acquire()?;
    if let Some(prev) = job.0.lock().await.take() {
        prev.discard();
    }
    let (client, model) = editor_client(&app)?;
    let app_data = app.path().app_data_dir().map_err(|e| format!("アプリのデータフォルダが見つかりません: {e}"))?;
    let base = build_job::staging_base(&app_data);
    build_job::clean_leftovers(&base, &root);
    let staging = harness::package_build::Staging::prepare(&root, &build_job::new_staging_dir(&base))?;
    cancel.0.store(false, std::sync::atomic::Ordering::Relaxed);
    let mut progress = |line: String| {
        let _ = app.emit("edit-build-progress", line);
    };
    let step = if budget == 0 { harness::package_build::DEFAULT_BUILD_BUDGET } else { budget };
    let gate = harness::package_build::TokenBudget::new(
        step,
        build_job::SlotAsk {
            slot: &reply.0,
            cancel: &cancel.0,
            announce: |at| {
                let _ = app.emit("edit-build-budget", at);
            },
        },
    );
    let t0 = std::time::Instant::now();
    let result =
        harness::package_build::run_build(&client, &request, &plan, &staging, &cancel.0, &gate, &mut progress).await;
    let head = || build_job::LogHead {
        root: root.display().to_string(),
        model_id: model.clone(),
        request: request.clone(),
    };
    let elapsed_ms = t0.elapsed().as_millis() as u64;
    let outcome = match result {
        Ok(o) => o,
        Err(errs) => {
            let msg = format!("計画を受け付けられませんでした:\n{}", errs.join("\n"));
            write_build_log(
                &app,
                &build_job::run_log(
                    head(),
                    &plan,
                    None,
                    client.usage_ledger(),
                    build_job::BudgetLog::of(&gate),
                    elapsed_ms,
                    Some(msg.clone()),
                ),
            );
            staging.discard();
            return Err(msg);
        }
    };
    // 実行中に編集モードを出た・別のパッケージへ移った: 結果の行き先が無いので捨てる
    // (frontend は実行中に編集モードを出させない — これは二層目)。トークンは使っているので記録は残す。
    let left = (editor_root.0.lock().await.as_deref() != Some(root.as_path()))
        .then(|| "組み立ての途中で編集モードを出たので、結果は捨てました".to_string());
    write_build_log(
        &app,
        &build_job::run_log(
            head(),
            &plan,
            Some(&outcome),
            client.usage_ledger(),
            build_job::BudgetLog::of(&gate),
            elapsed_ms,
            left.clone(),
        ),
    );
    if let Some(msg) = left {
        staging.discard();
        return Err(msg);
    }
    let view = build_job::view_of(&outcome, &model);
    *job.0.lock().await = Some(build_job::BuildJob::new(root, staging, outcome.files));
    Ok(view)
}

/// `build_apply` の返り。`files` は書いた後のファイル一覧 (新規が増える — 1 往復で UI が揃う)。
#[derive(Serialize)]
struct BuildApplyView {
    #[serde(flatten)]
    report: harness::package_build::ApplyReport,
    files: Vec<editor::EditorFileEntry>,
}

/// 変更セットのうち `paths` をディスクへ書く (spec 38 決定 9・10)。実行中にディスクの本文が
/// 変わったファイルは書かない (`conflicts`)。書庫版なら `fork` で出所メタを消す (確認は frontend)。
/// 変更セットはここで終わる (一時フォルダも消える)。組み立てた時と別のパッケージを編集中なら
/// 書かず、変更セットは残す。
#[tauri::command]
async fn build_apply(
    app: tauri::AppHandle,
    paths: Vec<String>,
    fork: bool,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
    job: tauri::State<'_, BuildJobState>,
) -> Result<BuildApplyView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は適用できません".into());
    }
    // 編集ルートの lock を書き終えるまで持つ (保存と同じ — 書いている間に編集ルートが替わらない)。
    let root_guard = editor_root.0.lock().await;
    let mut slot = job.0.lock().await;
    let Some(j) = slot.as_ref() else {
        return Err("適用できる変更セットがありません".into());
    };
    j.check_root(root_guard.as_deref())?;
    let j = slot.take().expect("直前に在ることを確かめた");
    drop(slot);
    let root = j.root().to_path_buf();
    let report = j.apply(&paths, fork, update::SOURCE_META_FILES);
    write_build_log(
        &app,
        &build_job::BuildLog::Apply {
            root: root.display().to_string(),
            written: report.written.clone(),
            conflicts: report.conflicts.clone(),
            errors: report.errors.clone(),
            forked: report.forked,
        },
    );
    Ok(BuildApplyView { report, files: editor::list_files(&root) })
}

/// 変更セットを適用せずに捨てる (一時フォルダも消す)。無ければ何もしない。
#[tauri::command]
async fn build_discard(job: tauri::State<'_, BuildJobState>) -> Result<(), String> {
    if let Some(j) = job.0.lock().await.take() {
        j.discard();
    }
    Ok(())
}

/// 組み立ての取り消し (ファイル境界と周回境界で効く。飛行中の 1 呼び出しは完走)。
/// 止めても書き終えたファイルは変更セットに残る。計画 (1 往復) は取り消せない。
/// 費用の確認を待っている最中なら、その待ちに「止める」を返す (取り消しを立ててから返す順が要 —
/// [`build_job::SlotAsk`])。
#[tauri::command]
async fn build_cancel(
    cancel: tauri::State<'_, BuildCancel>,
    reply: tauri::State<'_, BuildBudgetReply>,
) -> Result<(), String> {
    cancel.0.store(true, std::sync::atomic::Ordering::Relaxed);
    reply.0.reply(false);
    Ok(())
}

/// 費用の確認への答え (spec 38「費用の上限」)。`proceed` = 続ける。待っている確認が無ければ何もしない
/// (組み立てが既に終わった・取り消しで答えが済んだ)。
#[tauri::command]
async fn build_budget_reply(proceed: bool, reply: tauri::State<'_, BuildBudgetReply>) -> Result<(), String> {
    reply.0.reply(proceed);
    Ok(())
}

// =============================================================================
// 多人数プレイ (spec 23 Phase B) — participants / 入力窓 / 開帳カウンタ
// =============================================================================

/// 卓の参加者 1 人 (契約 `Multiplayer.participants` の実装)。
/// 「誰がどの entity を操作するか」の正 — 合成 prompt の発話者名 = display_name /
/// ops の帰属 = entity_id / 宛先別 view の viewer 解決もこれ。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
struct Participant {
    peer_id: String,
    entity_id: String,
    display_name: String,
}

/// 入力窓の現況 (participants 宣言順)。ホスト frontend が「入力待ち: ○○」表示と
/// 締切判断 (all_submitted) に使い、Phase D では timer_sync と併せてゲストにも配る。
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
struct InputStatusView {
    /// 提出済みの peer_id 列。
    submitted: Vec<String>,
    /// 未提出の peer_id 列 (締切で「黙っている」になる)。
    waiting: Vec<String>,
}

/// ダイス開帳の順序カウンタ (契約 `messages.reveal_order` の中身)。
/// total = このターンに伏せられたダイス行数 (rolls + checks + stat_rolls)、
/// revealed = 開帳済みの数。先着勝ち = ホストの受信順 (session lock の獲得順) で単調に進む。
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RevealView {
    revealed: u32,
    total: u32,
}

impl RevealView {
    /// 新しいダイス束で伏せ直す (受理ターン / プッシュ振り直し / 対決ラウンドの開始点)。
    fn conceal(total: usize) -> Self {
        Self { revealed: 0, total: total as u32 }
    }
    /// 次の 1 枚を開帳する (上限で飽和 = 二重クリック・競合は自然に無害)。
    fn advance(&mut self) {
        if self.revealed < self.total {
            self.revealed += 1;
        }
    }
    /// 全開帳 (演出オフ・脱出口)。
    fn complete(&mut self) {
        self.revealed = self.total;
    }
}

/// participants の宣言を検証する (set_participants の門番)。
/// - 空でない / peer_id・entity_id とも重複なし
/// - **主人公スロット (entity_id = player) がちょうど 1 行**、かつ **ホストがそれを操作する**
///   (2026-07-24 決定 3 改訂: ホスト=player 固定。ゲストが主人公を執って落ちると中心 entity が彫像化するため)
/// - 仲間の entity は scenario.party に宣言済み (spec 23 (b): 操作可能なのはロスターの仲間だけ。
///   全 characters を許すと villain/merchant のような GM 専用 NPC まで割り当てられる穴を塞ぐ)
/// - host_peer_id は participants の 1 行
fn validate_participants(
    parts: &[Participant],
    host_peer_id: &str,
    scenario: &Scenario,
) -> Result<(), String> {
    if parts.is_empty() {
        return Err("参加者が空です".into());
    }
    let mut peers = std::collections::BTreeSet::new();
    let mut entities = std::collections::BTreeSet::new();
    for p in parts {
        if !peers.insert(p.peer_id.as_str()) {
            return Err(format!("peer_id が重複しています: {}", p.peer_id));
        }
        if !entities.insert(p.entity_id.as_str()) {
            return Err(format!("同じ entity を複数人が操作しています: {}", p.entity_id));
        }
        if p.entity_id != PLAYER && !scenario.party.contains(&p.entity_id) {
            return Err(format!(
                "パーティ外の entity です: {} (party に宣言された仲間だけがプレイヤーに割り当てられます)",
                p.entity_id
            ));
        }
    }
    let players = parts.iter().filter(|p| p.entity_id == PLAYER).count();
    if players != 1 {
        return Err(format!(
            "主人公 (entity_id=player) の枠はちょうど 1 人が必要です (現在 {players} 人)"
        ));
    }
    // ホストは常に主人公を操作する (2026-07-24 決定 3 改訂)。ゲストが主人公を執って落ちると
    // 中心 entity (AddItem→player / gate 既定 / 所持表示の既定) が「黙っている」彫像になる。
    // ホストは正本/AI/決断を握る最安定 peer なので、主人公をそこに結ぶと故障モードが
    // 「卓が生きている = 主人公は操作されている / ホスト断 = 卓ごと消える」の二択に畳める。
    match parts.iter().find(|p| p.peer_id == host_peer_id) {
        None => return Err(format!("ホスト ({host_peer_id}) が参加者に居ません")),
        Some(host) if host.entity_id != PLAYER => {
            return Err(format!(
                "ホスト ({host_peer_id}) は主人公 (entity_id=player) を操作してください (現在 {})",
                host.entity_id
            ));
        }
        Some(_) => {}
    }
    Ok(())
}

/// 入力窓の現況を organize する (participants 宣言順で安定)。
fn input_status_of(
    parts: &[Participant],
    inputs: &std::collections::BTreeMap<String, String>,
) -> InputStatusView {
    let (submitted, waiting) = parts
        .iter()
        .map(|p| p.peer_id.clone())
        .partition(|id| inputs.contains_key(id));
    InputStatusView { submitted, waiting }
}

impl GameSession {
    /// ホスト画面の viewer entity。participants 未設定 (単騎) は主人公。
    /// 主人公スロットはホストとは限らない (決定 3) — ホストが仲間を操作する卓では
    /// ホストの画面も本人の秘密だけを見る (ホストは正本とセーブでは全知だが、
    /// 画面はプレイヤーとしての視界に揃える)。
    fn viewer_entity(&self) -> String {
        self.host_peer
            .as_deref()
            .and_then(|hp| self.participants.iter().find(|p| p.peer_id == hp))
            .map(|p| p.entity_id.clone())
            .unwrap_or_else(|| PLAYER.to_string())
    }

    /// harness prompt 層へ渡す party (2 人以上で多人数接地が入る)。
    fn party_members(&self) -> Vec<harness::PartyMember> {
        self.participants
            .iter()
            .map(|p| harness::PartyMember {
                entity: p.entity_id.clone(),
                name: p.display_name.clone(),
            })
            .collect()
    }
}

// =============================================================================
// helpers
// =============================================================================

/// リポジトリ root (scenarios/ characters/ memoria/ が在る所)。
/// `app/src-tauri` からコンパイル時に解決 (cwd 非依存)。
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

/// LLM 設定 (.env) の永続化先: `app_data_dir/.env`。saves/logs/packages と同じ per-user
/// 書込可能な場所で、**配布 exe でも書ける**。旧 `repo_root()/.env` はビルド時に焼いた開発パス
/// (CARGO_MANIFEST_DIR/../..) で、インストール版では存在せず保存に失敗していた (spec 07 の
/// app_data_dir 移行漏れ)。`set_llm_config` が書き、起動時 setup がここから読む。
fn config_env_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join(".env"))
}

/// 改名 (Kataribe → Lorekeel) の告知材料。**旧インストールが在ったときだけ** `old_dir` が
/// 入る — frontend はそれを見て一度きりの告知を出す (新規ユーザーには何も出さない)。
#[tauri::command]
fn rename_notice(notice: tauri::State<'_, rename::RenameNotice>) -> rename::RenameNotice {
    notice.inner().clone()
}

/// パスを字句的に正規化する (`.`/`..` を畳み、native 区切りに統一)。
/// **Tauri asset protocol は `..` を含むパスを 403 で拒否する** (トラバーサル防止) ため、
/// scope 許可・アセット解決の前に絶対パスを綺麗にしておく (repo_root が `../..` を残すのが原因)。
fn normalize_path(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

// =============================================================================
// 会話ログのテキスト保存 (ユーザーFB 2026-07-09)
// =============================================================================

/// ログの既定置き場: `app_data_dir/logs`。設定でフォルダを指定しなければここへ書く。
fn default_log_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("logs"))
}

/// 有効なログフォルダを解決する (指定が空なら既定へ)。
fn resolve_log_dir(app: &tauri::AppHandle, folder: &str) -> Result<PathBuf, String> {
    if folder.trim().is_empty() {
        default_log_dir(app).ok_or_else(|| "アプリデータ置き場を解決できません".to_string())
    } else {
        Ok(PathBuf::from(folder.trim()))
    }
}

/// 既定ログフォルダのパス (設定ダイアログの placeholder 表示用)。
#[tauri::command]
fn get_default_log_dir(app: tauri::AppHandle) -> String {
    default_log_dir(&app).map(|d| d.to_string_lossy().into_owned()).unwrap_or_default()
}

/// 会話ログを 1 テキストファイルへ保存する。ファイル名は frontend が組む
/// (日時 + パッケージ名。locale-aware な日時整形は JS 側が得意)。返り値は書いた絶対パス。
/// **ファイル名はパス要素を含まない単一名に限る** (トラバーサル遮断 = zip 展開と同じ思想)。
#[tauri::command]
fn save_log_file(
    app: tauri::AppHandle,
    folder: String,
    file_name: String,
    content: String,
) -> Result<String, String> {
    if file_name.is_empty()
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name.contains("..")
    {
        return Err("不正なファイル名です".to_string());
    }
    let dir = resolve_log_dir(&app, &folder)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("フォルダを作成できません: {e}"))?;
    let path = dir.join(&file_name);
    std::fs::write(&path, content).map_err(|e| format!("書き込みに失敗しました: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

// --- spec 24: 画像生成 (挿絵) ------------------------------------------------------------

/// 既定の挿絵フォルダ (`app_data_dir/images`、ログと同じ流儀)。
fn default_image_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("images"))
}

fn resolve_image_dir(app: &tauri::AppHandle, folder: &str) -> Result<PathBuf, String> {
    if folder.trim().is_empty() {
        default_image_dir(app).ok_or_else(|| "アプリデータ置き場を解決できません".to_string())
    } else {
        Ok(PathBuf::from(folder.trim()))
    }
}

#[tauri::command]
fn get_default_image_dir(app: tauri::AppHandle) -> String {
    default_image_dir(&app).map(|d| d.to_string_lossy().into_owned()).unwrap_or_default()
}

#[tauri::command]
fn open_image_folder(app: tauri::AppHandle, folder: String) -> Result<(), String> {
    let dir = resolve_image_dir(&app, &folder)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("フォルダを作成できません: {e}"))?;
    open_in_file_manager(&dir)
}

/// API キーの env 名 (契約 config_sources)。comfy は鍵を持たない。
fn image_api_key_env(provider: image_gen::Provider) -> Option<&'static str> {
    match provider {
        image_gen::Provider::Openai => Some("IMAGE_API_KEY_OPENAI"),
        image_gen::Provider::Gemini => Some("IMAGE_API_KEY_GEMINI"),
        image_gen::Provider::Meta => Some("IMAGE_API_KEY_META"),
        image_gen::Provider::Xai => Some("IMAGE_API_KEY_XAI"),
        image_gen::Provider::Comfy => None,
    }
}

fn image_api_key(provider: image_gen::Provider) -> String {
    image_api_key_env(provider)
        .and_then(|k| std::env::var(k).ok())
        .unwrap_or_default()
}

/// 画像生成の API キー (設定タブの初期値。LLM キーと同じ信頼水準で UI は伏せ字表示)。
#[derive(Serialize)]
struct ImageApiKeysView {
    openai: String,
    gemini: String,
    meta: String,
    xai: String,
}

#[tauri::command]
fn get_image_api_keys() -> ImageApiKeysView {
    ImageApiKeysView {
        openai: image_api_key(image_gen::Provider::Openai),
        gemini: image_api_key(image_gen::Provider::Gemini),
        meta: image_api_key(image_gen::Provider::Meta),
        xai: image_api_key(image_gen::Provider::Xai),
    }
}

/// API キーの保存: プロセス env を即時差し替え + `app_data/.env` へ永続化 (set_llm_config 同型)。
#[tauri::command]
fn set_image_api_key(
    app: tauri::AppHandle,
    provider: image_gen::Provider,
    api_key: String,
) -> Result<(), String> {
    let Some(key_name) = image_api_key_env(provider) else {
        return Ok(()); // comfy は鍵を持たない
    };
    std::env::set_var(key_name, &api_key);
    persist_config(&app, &[(key_name.to_string(), api_key)]).map(|_| ())
}

/// 接続テスト (画像は作らない)。
#[tauri::command]
async fn image_gen_probe(config: image_gen::ImageGenConfig) -> Result<String, String> {
    let key = image_api_key(config.provider);
    image_gen::probe(&config, &key).await.map_err(|e| e.to_string())
}

/// 生成結果 (frontend へ)。
#[derive(Serialize)]
struct GeneratedImageView {
    /// 表示用 data URL (img-src data: は開いている)。
    data_url: String,
    /// **最終送信文字列** (spec 27 B-5)。手書きならそれ自身、そうでなければ
    /// 「スタイル原文 + プロンプト書きの出力」の合成結果 — UI が「送られた文」を示す。
    prompt: String,
    mime: String,
    /// 送信合計の上限 (`ref_stock::SEND_TOTAL_MAX_BYTES`) を超えて**送らなかった**参照画像の名前
    /// (後ろから落とす)。参照ストックの一覧は 1 枚ごとの省略理由を出すが、合計での切り捨ては
    /// 生成時にしか決まらないので、ここで返して frontend がトーストへ (黙ると「参照が効かない」
    /// としか見えない = #83 と同じ症状。failures #98 の棚卸し)。
    dropped_refs: Vec<String>,
    /// 履歴 (spec 37) への書き込みに失敗したときの理由。生成そのものは成功しているので Err にせず、
    /// frontend がトーストで告げる (沈黙にしない = failures #98 の線)。
    history_warning: Option<String>,
}

/// 挿絵を 1 枚生成する (契約 commands.generate_image)。
///
/// ロックは**二度に分けて**取る: ①素材 (scenario/state/語り) と GM の LLM 設定・場面世代を写す
/// → ロックを離す → プロンプト書き (generate) と画像 HTTP (数十秒〜分) を**ロック無しで**待つ →
/// ②再ロックして世代が一致すれば原本を置く。生成の間ターンが回せなくなるのを避けるため。
/// 世代不一致 (生成中に新規/ロード/遷移) は破棄して Err (トーストに理由)。
/// spec 36: 読み上げの OpenAI 互換経路 (1 文を合成して base64 で返す)。鍵は持たない。
/// 失敗は `TtsRouteError` (serde tag `kind`) のまま返し、frontend が 4 種を区別して文面にする。
#[tauri::command]
async fn synthesize_speech(
    config: tts::TtsRouteConfig,
    text: String,
) -> Result<tts::SpeechView, tts::TtsRouteError> {
    tts::synthesize(&config, &text).await
}

#[tauri::command]
async fn generate_image(
    app: tauri::AppHandle,
    config: image_gen::ImageGenConfig,
    // direction = この一枚への追加指示 (spec 27 B-2、揮発。プロンプト書きへ渡す)。
    // prompt_override = 手書きの最終プロンプト (B-3)。**非空ならプロンプト書きを呼ばず
    // verbatim で送る** — ダイアログに見えているものがそのまま送られる。
    direction: Option<String>,
    prompt_override: Option<String>,
    // 履歴 (spec 37) の置き場 = 設定「ログ」のフォルダ (空なら既定 app_data/logs)。
    // `generated_images/` はその下に切る。
    history_folder: Option<String>,
    session: tauri::State<'_, SharedSession>,
) -> Result<GeneratedImageView, String> {
    // ① 素材を写す (参照ストック spec 27 もここで読む — パッケージのフォルダは session が知る)。
    let (messages, llm_config, seq, refs, dropped_refs, stem) = {
        let guard = session.lock().await;
        let sess = guard
            .as_ref()
            .ok_or("ゲームが開始されていません (先に new_game を呼んでください)")?;
        let max = image_gen::max_refs(config.provider);
        // **package の settings_sheets は種**。効くのはセッションフォルダの現物だけ (spec 27)。
        let dir = session_refs_dir(&app, sess, max)?;
        let (sheets, _skipped) = ref_stock::load_refs(&dir, max);
        // 送信合計の上限 — Gemini の inline は base64 で 4/3 に膨らむので、超過は後ろから落とす。
        let sizes: Vec<(String, u64)> =
            sheets.iter().map(|s| (s.name.clone(), s.bytes.len() as u64)).collect();
        let (keep, dropped) = ref_stock::trim_to_total(&sizes, ref_stock::SEND_TOTAL_MAX_BYTES);
        if !dropped.is_empty() {
            eprintln!("[image] 参照の合計が上限を超えたので落としました: {dropped:?}");
        }
        let refs: Vec<image_gen::RefImage> = sheets
            .into_iter()
            .take(keep)
            .map(|s| image_gen::RefImage { name: s.name, mime: s.mime.to_string(), bytes: s.bytes })
            .collect();
        let style = match config.style() {
            image_gen::PromptStyle::Tags => harness::ImagePromptStyle::Tags,
            image_gen::PromptStyle::Prose => harness::ImagePromptStyle::Prose,
        };
        let req = harness::build_image_prompt_request(
            &sess.scenario,
            &sess.state,
            sess.last_narration(),
            &config.user_prefix,
            direction.as_deref().unwrap_or_default(),
            style,
            refs.len(),
        );
        (
            harness::image_prompt_messages(&req),
            sess.client.config().clone(),
            sess.scene_seq,
            refs,
            dropped,
            // 履歴の鍵 (spec 37 D2)。世代が合わず表示を捨てる絵も書くので、ロックの外で使えるよう写す。
            package_save_stem(&sess.package_root),
        )
    };
    // 手書き (prompt_override) があるならプロンプト書きは**呼ばない** — 手書きが最終形なので、
    // LLM を通す意味が無いうえ、待ち時間と課金だけ増える (spec 27 B-3)。
    let override_text = prompt_override.unwrap_or_default();
    let prompt = if override_text.trim().is_empty() {
        let writer = LlmClient::new(llm_config)
            .map_err(|e| e.to_string())?
            .with_role("image_prompt")
            .with_usage_sink(app.state::<UsageState>().sink());
        let scene =
            tokio::time::timeout(std::time::Duration::from_secs(60), writer.generate(messages))
                .await
                .map_err(|_| "プロンプト書きがタイムアウトしました (60 秒)".to_string())?
                .map_err(|e| format!("プロンプト書きに失敗: {e}"))?;
        let scene = llm_client::strip_reasoning_blocks(&scene).trim().trim_matches('"').to_string();
        if scene.trim().is_empty() {
            return Err("プロンプト書きが空の応答を返しました".into());
        }
        // **スタイルは LLM を通さず原文のまま前置きする** (通すと言い換えられ、タグ列の原文が
        // 保たれない = spec 27 の動機 2)。
        harness::compose_image_prompt(&config.user_prefix, &scene, "")
    } else {
        harness::compose_image_prompt("", "", &override_text)
    };
    // 画像 HTTP (ロック無し)。
    let key = image_api_key(config.provider);
    // seed 固定 (spec 27 B-4): 参照やプロンプトを差し替えて比べるには、サンプリングの運を
    // 止めないと差が読めない。固定しないときは従来どおり毎回引き直す。
    let seed = if config.lock_seed {
        config.seed
    } else {
        u64::from(std::process::id())
            ^ (seq.wrapping_mul(0x9E37_79B9_7F4A_7C15))
            ^ (std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0))
    };
    let generated = image_gen::generate(&config, &key, &prompt, seed, &refs)
        .await
        .map_err(|e| e.to_string())?;
    // 利用量 (spec 30 Phase B)。世代不一致で捨てる場合でも課金は起きているので先に記録する。
    app.state::<UsageState>().record_image(config.provider.as_str(), &generated.usage);
    // 履歴 (spec 37 D3/D4): 成功した絵は世代を問わず書く。失敗は警告に畳んで生成は通す。
    let history_warning = match resolve_log_dir(&app, history_folder.as_deref().unwrap_or_default()) {
        Ok(log_dir) => {
            let dir = image_history::dir_under(&log_dir);
            image_history::save(&dir, &stem, unix_ms_now(), &generated.mime, &generated.bytes)
                .err()
                .map(|e| format!("履歴への保存に失敗しました ({}): {e}", dir.display()))
        }
        Err(e) => Some(format!("履歴の置き場を解決できません: {e}")),
    };
    // ② 世代が一致するときだけ置く。
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが終了しています")?;
    if sess.scene_seq != seq {
        return Err("場面が変わったため生成した挿絵を破棄しました (履歴には残っています)".into());
    }
    let data_url = image_gen::data_url(&generated.mime, &generated.bytes);
    sess.last_image = Some((generated.mime.clone(), generated.bytes));
    Ok(GeneratedImageView { data_url, prompt, mime: generated.mime, dropped_refs, history_warning })
}

/// 現在時刻の unix ミリ秒 (履歴のファイル名)。時計が 1970 より前なら 0。
fn unix_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 履歴フォルダを解決し asset:// のスコープへ許す (サムネイルとプレビューはこの経路で描く)。
fn history_dir_allowed(app: &tauri::AppHandle, folder: &str) -> Result<PathBuf, String> {
    let dir = image_history::dir_under(&resolve_log_dir(app, folder)?);
    if dir.is_dir() {
        let _ = app.asset_protocol_scope().allow_directory(&dir, false);
    }
    Ok(dir)
}

/// 挿絵の履歴 (spec 37): 現在のセッションのパッケージの絵だけを新しい順で返す。
/// 一覧はフォルダを読んで組む (索引は持たない)。フォルダ不在は空。
#[tauri::command]
async fn list_generated_images(
    app: tauri::AppHandle,
    folder: Option<String>,
    session: tauri::State<'_, SharedSession>,
) -> Result<Vec<image_history::Entry>, String> {
    let stem = {
        let guard = session.lock().await;
        let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
        package_save_stem(&sess.package_root)
    };
    let dir = history_dir_allowed(&app, folder.as_deref().unwrap_or_default())?;
    Ok(image_history::list(&dir, &stem))
}

/// 履歴から 1 枚消す (spec 37 D6)。この盤面の履歴ファイルの名前でなければ拒む。返りは更新後の一覧。
#[tauri::command]
async fn delete_generated_image(
    app: tauri::AppHandle,
    folder: Option<String>,
    file_name: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<Vec<image_history::Entry>, String> {
    let stem = {
        let guard = session.lock().await;
        let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
        package_save_stem(&sess.package_root)
    };
    let dir = history_dir_allowed(&app, folder.as_deref().unwrap_or_default())?;
    image_history::delete(&dir, &stem, &file_name)?;
    Ok(image_history::list(&dir, &stem))
}

/// 履歴の 1 枚を OS の保存ダイアログで選んだ場所へ**コピー**する (spec 37 追補, 2026-11-26
/// ユーザー要望「ゴミ箱の左にダウンロードマーク → 保存先を選んでコピー」)。元のファイルは残す。
///
/// 名前の検査 (この盤面の履歴ファイルだけ) はダイアログを開く**前**に済ませ、読めない名前では
/// ダイアログを出さない。stem はセッションから取るので async にし、ダイアログだけを
/// `run_on_main_thread` でメインスレッドへ渡す (`pick_package_folder` が同期 command にしている
/// のと同じ理由 = モーダルのメッセージポンプ。同期 command にするとセッションのロックを
/// メインスレッドで待つことになり、ターンの処理中は画面ごと固まる)。
/// 返りは書いたパス、キャンセルなら None。
#[tauri::command]
async fn export_generated_image(
    app: tauri::AppHandle,
    folder: Option<String>,
    file_name: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<Option<String>, String> {
    let stem = {
        let guard = session.lock().await;
        let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
        package_save_stem(&sess.package_root)
    };
    let dir = image_history::dir_under(&resolve_log_dir(&app, folder.as_deref().unwrap_or_default())?);
    if image_history::parse(&stem, &file_name).is_none() {
        return Err(format!("この盤面の履歴ではありません: {file_name}"));
    }
    if !dir.join(&file_name).is_file() {
        return Err(format!("書き出す挿絵が見つかりません: {file_name}"));
    }
    let ext = file_name.rsplit_once('.').map(|(_, e)| e.to_string()).unwrap_or_else(|| "png".into());
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<PathBuf>>();
    let default_name = file_name.clone();
    app.run_on_main_thread(move || {
        let exts: Vec<&str> = if ext == "jpg" { vec!["jpg", "jpeg"] } else { vec![ext.as_str()] };
        let chosen = rfd::FileDialog::new()
            .set_title("挿絵を書き出す")
            .set_file_name(&default_name)
            .add_filter(format!("{} 画像", ext.to_uppercase()), &exts)
            .save_file();
        let _ = tx.send(chosen);
    })
    .map_err(|e| format!("保存ダイアログを開けません: {e}"))?;
    let Some(chosen) = rx.await.map_err(|_| "保存ダイアログから応答がありません".to_string())? else {
        return Ok(None);
    };
    let written = image_history::export(&dir, &stem, &file_name, &chosen)?;
    Ok(Some(written.to_string_lossy().into_owned()))
}

/// セッションの参照フォルダを返す (無ければ**初回だけ**パッケージの種を写す、spec 27 決定 3)。
/// 写し取りは「フォルダが存在しないとき」だけで、ファイル数は見ない (全削除で空になっても
/// 初期化済み) — 判定材料をフォルダの存在ひとつに寄せ、マーカーという第二の真実源を作らない。
fn session_refs_dir(
    app: &tauri::AppHandle,
    sess: &GameSession,
    max: usize,
) -> Result<PathBuf, String> {
    let dir = refs_dir(app, &sess.package_root).ok_or("app_data_dir を解決できない")?;
    ref_stock::ensure_seeded(&dir, &sess.package_root, max)
        .map_err(|e| format!("参照画像の写し取りに失敗: {e}"))?;
    Ok(dir)
}

/// 設定タブ / 入れ替えダイアログが見る**実効値** (spec 27 A-7)。package の種でなく
/// セッションフォルダの現物を返す — ここが実際に送られる列でないと、置いたのに効かない
/// ときの理由が見えなくなる。出所 (同梱由来/プレイヤー) は持たない (決定 11)。
#[derive(Serialize)]
struct SettingsSheetsView {
    /// セッションフォルダの絶対パス (フォルダを開くボタン用)。
    dir: String,
    /// 送る順 (名前, bytes)。前詰め不変条件により ref1..k の順 = ワイヤの `%ref_1%..` と一致。
    picked: Vec<(String, u64)>,
    /// スキップ (名前, 理由 oversize|unsupported|over_limit)。
    skipped: Vec<(String, String)>,
    /// このプロバイダの枠数 (`MAX_REFS`)。UI はこれだけ枠を並べる。
    max: usize,
}

#[tauri::command]
async fn list_settings_sheets(
    app: tauri::AppHandle,
    provider: image_gen::Provider,
    session: tauri::State<'_, SharedSession>,
) -> Result<SettingsSheetsView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let max = image_gen::max_refs(provider);
    let dir = session_refs_dir(&app, sess, max)?;
    Ok(sheets_view(&dir, max))
}

/// セッションフォルダの現物 → view (3 つの変更コマンドも同じ形を返す = 1 往復で UI が更新される)。
fn sheets_view(dir: &Path, max: usize) -> SettingsSheetsView {
    let (sheets, skipped) = ref_stock::load_refs(dir, max);
    SettingsSheetsView {
        max,
        dir: dir.to_string_lossy().into_owned(),
        picked: sheets.into_iter().map(|s| (s.name, s.bytes.len() as u64)).collect(),
        skipped: skipped
            .into_iter()
            .map(|(name, reason)| {
                let reason = match reason {
                    ref_stock::RefSkip::Oversize => "oversize",
                    ref_stock::RefSkip::OverLimit => "over_limit",
                    ref_stock::RefSkip::Unrecognized => "unrecognized",
                };
                (name, reason.to_string())
            })
            .collect(),
    }
}

/// 直近の挿絵を参照の枠へ入れる (spec 27 A-4「入れ替え」)。**原本 bytes は backend が持ったまま**
/// で、frontend は画像を持ち回らない (IPC に bytes を流さない)。8MB 超は弾く (決定 8)。
#[tauri::command]
async fn set_reference_slot(
    app: tauri::AppHandle,
    provider: image_gen::Provider,
    slot: usize,
    session: tauri::State<'_, SharedSession>,
) -> Result<SettingsSheetsView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let (mime, bytes) = sess.last_image.as_ref().ok_or("参照に入れる挿絵がありません")?;
    let max = image_gen::max_refs(provider);
    let dir = session_refs_dir(&app, sess, max)?;
    ref_stock::put_slot(&dir, slot, mime, bytes, max)?;
    Ok(sheets_view(&dir, max))
}

/// ローカルファイルを参照の枠へ入れる (spec 27 追補、2026-08-24)。**bytes は raw body** で受ける
/// (JSON の number[] は 8MB で数千万要素になる)。WebView が WebP へ変換・縮小してから送る建前
/// だが、mime は**先頭バイトで嗅ぎ分けて**申告を信じない。枠番号とプロバイダはヘッダ。
#[tauri::command]
async fn put_reference_bytes(
    app: tauri::AppHandle,
    request: tauri::ipc::Request<'_>,
    session: tauri::State<'_, SharedSession>,
) -> Result<SettingsSheetsView, String> {
    let header = |name: &str| -> Option<String> {
        request.headers().get(name).and_then(|v| v.to_str().ok()).map(|s| s.to_string())
    };
    let slot: usize = header("x-slot").and_then(|s| s.parse().ok()).ok_or("枠番号がありません")?;
    let provider: image_gen::Provider = header("x-provider")
        .and_then(|p| serde_json::from_value(serde_json::Value::String(p)).ok())
        .ok_or("プロバイダが不明です")?;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("画像の本体がありません".into());
    };
    let mime = ref_stock::sniff_mime(bytes).ok_or("参照にできない形式です (png/jpg/webp のみ)")?;
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let max = image_gen::max_refs(provider);
    let dir = session_refs_dir(&app, sess, max)?;
    ref_stock::put_slot(&dir, slot, mime, bytes, max)?;
    Ok(sheets_view(&dir, max))
}

/// 同梱アセット (顔アイコン等) を参照の枠へ入れる (spec 27 追補、2026-08-26 ユーザー要望)。
///
/// **spec 25 が意図的に捨てた「誰の参照か」を、機械に推測させずに人が手で置く形で取り戻す経路**
/// — 右ペインの顔アイコンを枠へドラッグすると、そのキャラの絵が参照として送られる。engine も
/// 挿絵の機構も「誰の絵か」を知らないままでよい (照合しないという spec 25 の決定は不変)。
///
/// frontend は**アセット ID しか運ばない** (`set_reference_slot` と同じ流儀で IPC に bytes を
/// 流さない)。ID の検証は `resolve_asset` が担う (`^[A-Za-z0-9._-]{1,64}$` + `..` 除外 =
/// トラバーサル遮断、spec 01 Phase 0)。**mime は先頭バイトで嗅ぎ分ける** ので、`.svg` の
/// アイコン (houkago の moka.svg 等) はここで「参照にできない形式」として弾かれる — 画像
/// モデルは SVG を受け取れないので、静かに送って失敗させるより名指しで断る方がよい。
#[tauri::command]
async fn put_reference_from_asset(
    app: tauri::AppHandle,
    provider: image_gen::Provider,
    slot: usize,
    icon: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<SettingsSheetsView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let path = resolve_asset(&sess.package_root, AssetKind::Images, &icon)
        .ok_or("その画像がパッケージに見つかりません")?;
    let bytes = std::fs::read(&path).map_err(|e| format!("画像を読めません: {e}"))?;
    let mime = ref_stock::sniff_mime(&bytes)
        .ok_or("参照にできない形式です (png/jpg/webp のみ — SVG のアイコンは使えません)")?;
    let max = image_gen::max_refs(provider);
    let dir = session_refs_dir(&app, sess, max)?;
    ref_stock::put_slot(&dir, slot, mime, &bytes, max)?;
    Ok(sheets_view(&dir, max))
}

/// 生成済みの挿絵 (spec 37 の履歴フォルダ) から参照に入れる画像を OS のファイル選択ダイアログで
/// 選ばせる (spec 37 追補、2026-11-01 ユーザー要望「生成済みフォルダから」)。`pick_package_folder` と
/// 同じく rfd の custom command (= 同期・メインスレッド)。初期フォルダは `<ログフォルダ>/generated_images`
/// で、まだ無ければ作ってから開く (無いフォルダは初期位置に使えず OS の既定位置に落ちる)。
/// ダイアログの中で別のフォルダへ移って選んでもよい — 中身の検査は読む側 (`put_reference_from_path`)
/// が先頭バイトで行う。返りは選ばれた絶対パス、キャンセルなら None。
#[tauri::command]
fn pick_generated_image(app: tauri::AppHandle, folder: Option<String>) -> Result<Option<String>, String> {
    let log_dir = resolve_log_dir(&app, folder.as_deref().unwrap_or_default())?;
    let dir = image_history::dir_under(&log_dir);
    let _ = std::fs::create_dir_all(&dir);
    let mut dialog = rfd::FileDialog::new()
        .set_title("参照に入れる画像を選択")
        .add_filter("画像 (png / jpg / webp)", &["png", "jpg", "jpeg", "webp"]);
    if dir.is_dir() {
        dialog = dialog.set_directory(&dir);
    }
    Ok(dialog.pick_file().map(|p| p.to_string_lossy().into_owned()))
}

/// ディスク上の画像 (= `pick_generated_image` で選んだパス) を参照の枠へ入れる (spec 37 追補)。
/// bytes は backend が読むので IPC にはパスしか乗らない (`put_reference_from_asset` と同じ流儀)。
/// 大きさと mime は `ref_stock::read_image_file` が中身で判定する (拡張子の申告を信じない)。
#[tauri::command]
async fn put_reference_from_path(
    app: tauri::AppHandle,
    provider: image_gen::Provider,
    slot: usize,
    path: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<SettingsSheetsView, String> {
    let (mime, bytes) = ref_stock::read_image_file(Path::new(&path))?;
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let max = image_gen::max_refs(provider);
    let dir = session_refs_dir(&app, sess, max)?;
    ref_stock::put_slot(&dir, slot, mime, &bytes, max)?;
    Ok(sheets_view(&dir, max))
}

/// 参照の枠を消して後続を前へ詰める (spec 27 A-4「削除」/ 前詰め不変条件)。0 枚まで消せる
/// = 参照なし生成に戻る (spec 25 の byte 一致経路がそのまま受ける)。
#[tauri::command]
async fn delete_reference_slot(
    app: tauri::AppHandle,
    provider: image_gen::Provider,
    slot: usize,
    session: tauri::State<'_, SharedSession>,
) -> Result<SettingsSheetsView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let max = image_gen::max_refs(provider);
    let dir = session_refs_dir(&app, sess, max)?;
    ref_stock::delete_slot(&dir, slot)?;
    Ok(sheets_view(&dir, max))
}

/// 同梱の参照画像を入れ直す (spec 27 A-4)。**写し取りの初回限定を破る唯一の経路**で、
/// 現物を捨ててパッケージの種で置き換える。削除の不可逆性はこのボタンが解消する。
#[tauri::command]
async fn reseed_reference_stock(
    app: tauri::AppHandle,
    provider: image_gen::Provider,
    session: tauri::State<'_, SharedSession>,
) -> Result<SettingsSheetsView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let max = image_gen::max_refs(provider);
    let dir = refs_dir(&app, &sess.package_root).ok_or("app_data_dir を解決できない")?;
    ref_stock::seed_from_package(&dir, &sess.package_root, max)
        .map_err(|e| format!("入れ直しに失敗しました: {e}"))?;
    Ok(sheets_view(&dir, max))
}

/// 直近の挿絵を設定フォルダへ保存する (契約 storage)。返り値は書いた絶対パス。
#[tauri::command]
async fn save_generated_image(
    app: tauri::AppHandle,
    folder: String,
    stamp: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<String, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let (mime, bytes) = sess.last_image.as_ref().ok_or("保存する挿絵がありません")?;
    let pkg_name = sess
        .package_root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut name = image_gen::image_file_name(&stamp, &pkg_name, &sess.scenario.title, sess.state.turn);
    if mime == "image/jpeg" {
        name = name.replace(".png", ".jpg");
    } else if mime == "image/webp" {
        name = name.replace(".png", ".webp");
    }
    let dir = resolve_image_dir(&app, &folder)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("フォルダを作成できません: {e}"))?;
    let path = dir.join(&name);
    std::fs::write(&path, bytes).map_err(|e| format!("書き込みに失敗しました: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

/// パッケージフォルダを OS のフォルダ選択ダイアログで選ばせる (パッケージ一覧の「参照」)。
/// tauri-plugin-dialog を足さず rfd (ネイティブダイアログ) を custom command で完結させる
/// (open_log_folder が tauri-plugin-shell を避けたのと同じ「追加権限ゼロ」方針)。**同期コマンド
/// ゆえメインスレッドで走る** (Tauri v2) — モーダルダイアログのメッセージポンプが正しく回る。
/// `start` が実在フォルダなら初期ディレクトリに使う (前回追加したパッケージの親フォルダ)。
/// 返り値は選ばれた絶対パス、キャンセルなら None。
#[tauri::command]
fn pick_package_folder(start: Option<String>) -> Option<String> {
    let mut dialog = rfd::FileDialog::new().set_title("パッケージフォルダを選択");
    if let Some(dir) = start
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(Path::new)
        .filter(|p| p.is_dir())
    {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_folder().map(|p| p.to_string_lossy().into_owned())
}

/// ログフォルダを OS のファイルマネージャで開く (設定ダイアログのボタン)。
#[tauri::command]
fn open_log_folder(app: tauri::AppHandle, folder: String) -> Result<(), String> {
    let dir = resolve_log_dir(&app, &folder)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("フォルダを作成できません: {e}"))?;
    open_in_file_manager(&dir)
}

/// パッケージのフォルダを OS 標準のファイルマネージャで開く (一覧の「フォルダ」ボタン)。
///
/// 中身を直接いじって遊ぶ (改変・自作の下敷きにする) ための導線。パスは一覧が持つ登録済みの
/// ものなので、`list_packages` と**同じ解決** (`resolve_pkg_dir`) を通して同じ場所を指す。
/// 実在するフォルダのときだけ開く (存在しないパスをファイルマネージャに渡さない)。
///
/// 留意 (spec 17): 書庫から取得したパッケージを手で書き換えると tree_hash が変わり、
/// 更新時に「編集されています」の警告が出る (上書きで自分の改変が消えるのを防ぐ守り)。
#[tauri::command]
fn open_package_folder(path: String) -> Result<(), String> {
    let dir = resolve_pkg_dir(&path);
    if !dir.is_dir() {
        return Err(format!("フォルダが見つかりません: {}", dir.display()));
    }
    open_in_file_manager(&dir)
}

// =============================================================================
// パッケージエディタ (spec 28 Phase A) — 編集モード
// =============================================================================

/// `open_editor` の返り。ファイル一覧と、書庫由来か (バッジと初回保存のフォーク確認の素)。
/// `media` は**参照専用**の一覧 (images/ audios/ のアセット ID) — 編集経路には入らない。
#[derive(Serialize)]
struct EditorOpenView {
    files: Vec<editor::EditorFileEntry>,
    media: Vec<editor::EditorFileEntry>,
    from_site: bool,
    /// 正規化した編集ルートの絶対パス。frontend はここに rel_path を継いで
    /// `convertFileSrc` でサムネイルを描く (プレイ中パッケージとは限らないので必要)。
    root: String,
}

/// 卓 (multiplayer) がアクティブか。編集モードとの排他 (spec 28) — パッケージの中身は
/// `package_match` / relay キャッシュの鍵なので、卓の最中に変わると卓が黙って壊れる。
/// 一次ガードは frontend (鉛筆トグル / 卓開始の disable)、これは二層目の安全網
/// (`update_site_package` のプレイ中ガードと同型)。**ホスト側しか見えない** —
/// participants はホストの session にだけあり、ゲストの卓状態は frontend しか知らない
/// (GuestAssetRoot は解除経路が無く、卓の生死シグナルには使えない)。
async fn table_is_active(session: &SharedSession) -> bool {
    session.lock().await.as_ref().is_some_and(|s| !s.participants.is_empty())
}

/// 編集モードに入る: 編集ルートを登録してファイル一覧を返す。
#[tauri::command]
async fn open_editor(
    app: tauri::AppHandle,
    path: String,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
    job: tauri::State<'_, BuildJobState>,
) -> Result<EditorOpenView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は編集モードに入れません".into());
    }
    // 編集モードを出入りしたら組み立ての変更セットは捨てる (spec 38 C — 行き先が変わりうる)。
    if let Some(j) = job.0.lock().await.take() {
        j.discard();
    }
    let dir = resolve_pkg_dir(&path);
    if !dir.join("package.yaml").is_file() {
        return Err(format!("package.yaml が見つかりません: {}", dir.display()));
    }
    let canon = dir.canonicalize().map_err(|e| format!("フォルダを開けません: {e}"))?;
    let from_site = update::source_meta_path(&canon).is_some();
    let files = editor::list_files(&canon);
    let media = editor::list_media(&canon);
    // メディア一覧のサムネイルを asset:// で描くための許可 (new_game と同経路)。
    // **編集対象のパッケージはプレイ中のものとは限らない**ので、ここで別途許す。
    let _ = app.asset_protocol_scope().allow_directory(&canon, true);
    let root = canon.display().to_string();
    *editor_root.0.lock().await = Some(canon);
    Ok(EditorOpenView { files, media, from_site, root })
}

/// 編集モードを出る (登録解除)。
#[tauri::command]
async fn close_editor(
    editor_root: tauri::State<'_, EditorRoot>,
    job: tauri::State<'_, BuildJobState>,
) -> Result<(), String> {
    *editor_root.0.lock().await = None;
    if let Some(j) = job.0.lock().await.take() {
        j.discard();
    }
    Ok(())
}

/// 編集ルート内のファイルを読む。
#[tauri::command]
async fn read_editor_file(
    rel_path: String,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<String, String> {
    let guard = editor_root.0.lock().await;
    let Some(base) = guard.as_ref() else { return Err("編集モードではありません".into()) };
    let path = editor::resolve_in_root(base, &rel_path)?;
    std::fs::read_to_string(&path).map_err(|e| format!("読み込みに失敗しました: {e}"))
}

/// 保存の返り。`forked` なら出所メタが消えた (以後は手動配置扱い)。メタ削除だけ失敗したら
/// `forked=false` + 警告 — 保存本体は成功、frontend が from_site を保てば次の保存で再試行。
#[derive(Serialize)]
struct EditorSaveView {
    forked: bool,
    fork_warning: Option<String>,
}

/// 編集ルート内のファイルへ保存する。判定順は spec 28 A.6 で凍結:
/// ①卓ガード → ②パス検証 → ③原子書き込み → ④(fork) 出所メタ削除。
#[tauri::command]
async fn save_package_file(
    rel_path: String,
    text: String,
    fork: bool,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<EditorSaveView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は保存できません".into());
    }
    let guard = editor_root.0.lock().await;
    let Some(base) = guard.as_ref() else { return Err("編集モードではありません".into()) };
    let (forked, fork_warning) =
        editor::save_with_fork(base, &rel_path, &text, fork, update::SOURCE_META_FILES)?;
    Ok(EditorSaveView { forked, fork_warning })
}

/// 層 1 診断 (spec 28 Phase B): 単一ファイルで完結する検査。純テキストなので
/// 編集ルート不要 (CodeMirror の linter がデバウンスして呼ぶ)。
#[tauri::command]
async fn lint_editor_text(
    kind: String,
    text: String,
) -> Result<Vec<editor_lint::EditorDiagnostic>, String> {
    editor_lint::lint_text(&kind, &text)
}

/// 層 2 診断 (spec 28 Phase B): パッケージ全体の `inspect_package` + ファイル帰属。
/// ファイル横断の破れ (幻フラグ・死んだ参照・cast 不整合) はここでしか出ない。
#[tauri::command]
async fn inspect_editor_package(
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<Vec<editor_lint::EditorIssue>, String> {
    let root = {
        let guard = editor_root.0.lock().await;
        guard.clone().ok_or_else(|| "編集モードではありません".to_string())?
    };
    // 帰属は harness (spec 38 のステージングと同じ関数)。
    Ok(editor_lint::inspect_issues(&root))
}

/// 新規キャラクター作成の返り (spec 28 Phase D)。files は更新後の一覧
/// (1 往復で UI が揃う — ref_stock の変更系と同じ流儀)。
#[derive(Serialize)]
struct EditorCreateView {
    rel_path: String,
    files: Vec<editor::EditorFileEntry>,
    forked: bool,
    fork_warning: Option<String>,
}

/// 新規ファイルの雛形を作る (spec 28 Phase D、4 カテゴリ = scenario/character/memoria/
/// campaign)。判定順は保存と同じ: ①卓ガード → ②stem 検証 → ③原子書き込み → ④fork。
#[tauri::command]
async fn create_editor_file(
    category: String,
    stem: String,
    fork: bool,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<EditorCreateView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は作成できません".into());
    }
    let guard = editor_root.0.lock().await;
    let Some(base) = guard.as_ref() else { return Err("編集モードではありません".into()) };
    let (rel_path, forked, fork_warning) =
        editor::create_file(base, &category, &stem, fork, update::SOURCE_META_FILES)?;
    Ok(EditorCreateView { rel_path, files: editor::list_files(base), forked, fork_warning })
}

/// 新しいパッケージの骨格を作る (2026-09-04 ユーザー要望)。パッケージ一覧の「新規作成」から。
/// セッションにも編集ルートにも触らない (作るだけ。登録と編集モード入場は frontend の流れ)。
#[tauri::command]
fn create_local_package(parent: String, name: String, title: String) -> Result<String, String> {
    let root = editor::create_package(Path::new(parent.trim()), name.trim(), &title)?;
    Ok(root.to_string_lossy().into_owned())
}

/// ファイルの削除 (2026-08-27 に v1 昇格 = ユーザーFB)。package.yaml は editor 層が拒否。
/// 不可逆の確認は frontend の責務 (askConfirm)。返りはリネームと同じ形 (files と media の
/// 両方 — 削除はどちらにも効く経路なので、片方だけ返すと消した側の一覧が古いまま残る)。
#[tauri::command]
async fn delete_editor_file(
    rel_path: String,
    fork: bool,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<EditorListsView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は削除できません".into());
    }
    let guard = editor_root.0.lock().await;
    let Some(base) = guard.as_ref() else { return Err("編集モードではありません".into()) };
    delete_editor_file_view(base, rel_path, fork)
}

/// 削除の実体 (command の卓ガード・編集ルート解決の後)。純関数に切り出してあるのは
/// **返りの形をテストで固定する**ため — 消したファイルが一覧から消えていることは、
/// この返りを frontend がそのまま state に写す以上、ここでしか保証できない。
fn delete_editor_file_view(
    base: &std::path::Path,
    rel_path: String,
    fork: bool,
) -> Result<EditorListsView, String> {
    let (forked, fork_warning) =
        editor::delete_file(base, &rel_path, fork, update::SOURCE_META_FILES)?;
    Ok(EditorListsView {
        rel_path,
        files: editor::list_files(base),
        media: editor::list_media(base),
        rewritten: Vec::new(),
        rewrite_warning: None,
        forked,
        fork_warning,
    })
}

/// ファイル名の変更 (spec 28 追補、2026-08-28 ユーザー要望)。同じフォルダの中だけ。
/// テキストの改名は**参照が追随しない** (壊れることは層 2 の inspect が報告する)。
/// **アセットの改名は参照が追随する** (2026-09-14 ユーザー要望) — アセットは lint の射程外で
/// 切れても誰も報告しないので、YAML の image/icon/bgm/sound 欄を書き換える。改名の後に書くので、
/// 書き換えの失敗は改名を巻き戻さず警告で返す (一覧と実体をずらさない)。
#[tauri::command]
async fn rename_editor_file(
    rel_path: String,
    new_name: String,
    fork: bool,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<EditorListsView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は名前を変えられません".into());
    }
    let guard = editor_root.0.lock().await;
    let Some(base) = guard.as_ref() else { return Err("編集モードではありません".into()) };
    let old_rel = rel_path;
    let rel_path = editor::rename_file(base, &old_rel, &new_name)?;
    let (rewritten, rewrite_warning) = match editor::rewrite_asset_references(base, &old_rel, &rel_path) {
        Ok(files) => (files, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    let (forked, fork_warning) = editor::fork_meta(base, fork, update::SOURCE_META_FILES);
    Ok(EditorListsView {
        rel_path,
        files: editor::list_files(base),
        media: editor::list_media(base),
        rewritten,
        rewrite_warning,
        forked,
        fork_warning,
    })
}

/// リネームと削除の返り。**files と media を両方**返す (対象がどちらかは呼び出し側が
/// 知っているが、返りを分けると frontend に分岐が増える — 1 往復で両方揃える)。
/// 削除がこの形になったのは 2026-09-04 (ユーザー報告): 作成と同じ `files` だけの返りを
/// 使い回していたので、メディアを消しても一覧が古いまま残り「無反応」に見えた。
#[derive(Serialize)]
struct EditorListsView {
    rel_path: String,
    files: Vec<editor::EditorFileEntry>,
    media: Vec<editor::EditorFileEntry>,
    /// アセットの改名で参照を書き換えた YAML (相対パス)。削除では常に空。
    rewritten: Vec<String>,
    /// 参照の書き換えに失敗したとき (改名そのものは済んでいる)。
    rewrite_warning: Option<String>,
    forked: bool,
    fork_warning: Option<String>,
}

/// メディアの投入 (spec 28 追補、2026-08-28)。**raw body** で受ける
/// (`put_reference_bytes` と同じ流儀 — JSON の number[] は数 MB で数百万要素になる)。
/// 名前は `x-name` ヘッダ (落とされた元のファイル名。charset へ潰すのは editor 層)。
/// 行き先 (images/ audios/) は**中身の嗅ぎ分けで決まる** — 申告を信じない。
#[tauri::command]
async fn put_editor_media(
    request: tauri::ipc::Request<'_>,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<EditorMediaView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は追加できません".into());
    }
    let raw_name = request
        .headers()
        .get("x-name")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("asset")
        .to_string();
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("ファイルの本体がありません".into());
    };
    let guard = editor_root.0.lock().await;
    let Some(base) = guard.as_ref() else { return Err("編集モードではありません".into()) };
    let (dir, name) = editor::put_media(base, &raw_name, bytes)?;
    Ok(EditorMediaView { rel_path: format!("{dir}/{name}"), media: editor::list_media(base) })
}

/// クロップの書き戻し (spec 28 追補、2026-08-28)。**既存アセットを上書きする** —
/// 名前が変わると参照している YAML を全部書き直す羽目になるので、意図的に同じ ID を保つ。
/// 不可逆の確認は frontend の責務。
#[tauri::command]
async fn replace_editor_media(
    request: tauri::ipc::Request<'_>,
    session: tauri::State<'_, SharedSession>,
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<EditorMediaView, String> {
    if table_is_active(&session).await {
        return Err("卓の最中は編集できません".into());
    }
    let rel = request
        .headers()
        .get("x-rel")
        .and_then(|v| v.to_str().ok())
        .ok_or("対象がありません")?
        .to_string();
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("画像の本体がありません".into());
    };
    let guard = editor_root.0.lock().await;
    let Some(base) = guard.as_ref() else { return Err("編集モードではありません".into()) };
    editor::replace_media(base, &rel, bytes)?;
    Ok(EditorMediaView { rel_path: rel, media: editor::list_media(base) })
}

/// メディア操作の返り (投入・置換とも更新後の一覧込み = 1 往復で UI が揃う)。
#[derive(Serialize)]
struct EditorMediaView {
    rel_path: String,
    media: Vec<editor::EditorFileEntry>,
}

/// 補完語彙 (spec 28 Phase C)。編集モード入場時と保存成功時に frontend が取り直す
/// (id 語彙のソースはディスクの保存済み状態 — 未保存バッファの id は次の保存まで出ない)。
#[tauri::command]
async fn editor_vocabulary(
    editor_root: tauri::State<'_, EditorRoot>,
) -> Result<editor_vocab::EditorVocabulary, String> {
    let root = {
        let guard = editor_root.0.lock().await;
        guard.clone().ok_or_else(|| "編集モードではありません".to_string())?
    };
    Ok(editor_vocab::build_vocabulary(&root))
}

/// フォルダを OS 標準のファイルマネージャで開く (プラットフォーム別)。
fn open_in_file_manager(dir: &Path) -> Result<(), String> {
    os_open(&dir.to_string_lossy()).map_err(|e| format!("フォルダを開けません: {e}"))
}

/// フォルダ or URL を OS 標準ハンドラ (ファイルマネージャ / 既定ブラウザ) で開く。
/// tauri-plugin-shell を足さず std::process で完結させる (custom command ゆえ追加権限不要)。
/// Windows の `explorer <url>` / macOS の `open <url>` / Linux の `xdg-open <url>` は
/// いずれも URL を既定ブラウザへ委譲する。explorer は成功時も非0を返すので spawn の成否だけ見る。
fn os_open(target: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let program = "xdg-open";
    std::process::Command::new(program)
        .arg(target)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("開けません: {e}"))
}

/// spec 30 追補 (2026-09-13 ユーザー要望「コンテキスト長や単価表は prices.json から取得できる。
/// モデルに自動で割り当てられるか」): 価格表の 1 行。litellm 由来の
/// `https://betyourluck.github.io/prices.json` の形 (`key` + USD/100 万トークン + 任意欄)。
/// 知らない欄 (cache_write 等) は読み捨てる。**照合と欄埋めは frontend の純関数** (`prices.ts`) —
/// backend は取ってきて形を検めるだけ (CSP の connect-src が localhost 限定なので WebView からは
/// 直接叩けない = 画像生成・書庫と同じ理由でここに居る)。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct PriceEntry {
    key: String,
    #[serde(default)]
    max_input_tokens: Option<u64>,
    input_per_mtok: f64,
    output_per_mtok: f64,
    #[serde(default)]
    cache_read_per_mtok: Option<f64>,
}

/// 価格表全体。`version` はこの形式の版 (今は 1 だけを受ける — 版が上がって欄の意味が変わった表を
/// 黙って読むと**間違った金額**が登録に入る = 裁定 1 の「無いより悪い」側なので拒む)。
#[derive(Serialize, Deserialize, Debug)]
struct PriceTable {
    #[serde(default)]
    version: u32,
    /// 表の取得日 (表示用。「いつの価格か」を必ず添える)。
    #[serde(default)]
    fetched: String,
    models: Vec<PriceEntry>,
}

/// 価格表の本文 → `PriceTable` (純関数 = PoC の対象)。
fn parse_price_table(text: &str) -> Result<PriceTable, String> {
    // 二段で読む (#93 と同じ理由): 型付きで一度に読むと、構文の壊れが「string "key" は
    // PriceEntry ではない」のような型の文言に化けて、どこが壊れているか分からない。素の Value と
    // しても読めなければ詰まりは構文なので、そちらの行番号つき文言を出す (実例 2026-09-13: 手で足した
    // 行の `{` 抜けと `922,000` = 表を保守する人が直す場所を名指しできないと直せない)。
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("価格表の JSON が壊れています: {e}"))?;
    let t: PriceTable = serde_json::from_value(value).map_err(|e| format!("価格表の形式が読めません: {e}"))?;
    if t.version != 1 {
        return Err(format!("価格表の版 {} には対応していません (対応: 1)", t.version));
    }
    if t.models.iter().any(|m| {
        m.key.trim().is_empty()
            || !m.input_per_mtok.is_finite()
            || !m.output_per_mtok.is_finite()
            || m.input_per_mtok < 0.0
            || m.output_per_mtok < 0.0
            || m.cache_read_per_mtok.is_some_and(|c| !c.is_finite() || c < 0.0)
    }) {
        return Err("価格表に不正な行があります (空のキー・負や非数の単価)".to_string());
    }
    Ok(t)
}

/// 価格表の取得上限 (バイト)。1,700 行で 240KB なので 8MB は十分な余裕 = 巨大な応答で固まらない保険。
const PRICE_TABLE_MAX_BYTES: usize = 8 * 1024 * 1024;

/// 価格表を取ってくる (spec 30 追補)。URL はユーザー設定 (既定は betyourluck.github.io) —
/// **押したときだけ** (opt-in)。取った表は frontend が照合して単価 3 欄とコンテキスト長を
/// **フォームに埋めるだけ**で、保存は従来の「保存 + 登録モデルを更新」を通る (黙って書かない)。
#[tauri::command]
async fn fetch_price_table(url: String) -> Result<PriceTable, String> {
    let u = url.trim().to_string();
    if !(u.starts_with("http://") || u.starts_with("https://")) {
        return Err("価格表の URL は http:// または https:// で始めてください".to_string());
    }
    let res = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .connect_timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("HTTP クライアントの初期化に失敗: {e}"))?
        .get(&u)
        .send()
        .await
        .map_err(|e| format!("価格表に接続できません: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("価格表の取得に失敗しました: {}", res.status()));
    }
    if res.content_length().is_some_and(|n| n as usize > PRICE_TABLE_MAX_BYTES) {
        return Err("価格表が大きすぎます (8MB 超)".to_string());
    }
    let bytes = res.bytes().await.map_err(|e| format!("価格表の読み込みに失敗: {e}"))?;
    if bytes.len() > PRICE_TABLE_MAX_BYTES {
        return Err("価格表が大きすぎます (8MB 超)".to_string());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "価格表が UTF-8 ではありません".to_string())?;
    parse_price_table(text)
}

/// URL を既定ブラウザで開く (更新通知のクリック等)。http/https のみ受理。
/// URL は呼び出し側 (フロント) が持つ設定値 = 配布サイト。API 応答由来の URL は開かない
/// (攻撃者が誘導する外部 URL を踏まない — 開くのは常にユーザーが登録した siteUrl)。
#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    let u = url.trim();
    if !(u.starts_with("http://") || u.starts_with("https://")) {
        return Err("http:// または https:// の URL のみ開けます".to_string());
    }
    os_open(u)
}

/// 手動セーブスロットの本数 (spec 07 Phase D)。スロット番号は 1..=SAVE_SLOTS。
const SAVE_SLOTS: u8 = 5;

/// パッケージ dir の安定キー (FNV-1a 64bit hex)。オートセーブ/スロットのファイル名 stem。
/// 依存ゼロ・プロセス/バージョン非依存の安定ハッシュ。
fn package_save_stem(pkg_dir: &Path) -> String {
    let key = pkg_dir.to_string_lossy();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// セーブのファイル名 (拡張子込み)。`slot=None` はオートセーブ、`Some(n)` は手動スロット n。
/// 純関数 = PoC でスロット同士・オートセーブとの非衝突を固定する。
fn save_file_name(stem: &str, slot: Option<u8>) -> String {
    match slot {
        None => format!("{stem}.yaml"),
        Some(n) => format!("{stem}_slot{n}.yaml"),
    }
}

/// セーブの置き場 (`app_data_dir/saves`)。app data dir = OS 標準のアプリデータ置き場 —
/// 配布 zip を差し替えてもセーブが消えない (パッケージフォルダを汚さない)。
fn saves_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("saves"))
}

/// 参照ストックの置き場 (spec 27): `app_data_dir/refs/<パッケージパスの FNV>`。
/// FNV は `package_save_stem` と**同じ関数**で求める (入力はパッケージパスのみ・スロット番号は
/// `save_file_name` が別途付与する) = 粒度は**パッケージ単位**。プレイスルー単位にすると
/// ロードのたびに育てた参照が巻き戻る (決定 2)。
fn refs_root(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("refs"))
}

fn refs_dir(app: &tauri::AppHandle, pkg_dir: &Path) -> Option<PathBuf> {
    Some(refs_root(app)?.join(package_save_stem(pkg_dir)))
}

/// パッケージ別オートセーブのパス (spec 07 Phase C): `saves/<パスのFNVハッシュ>.yaml`。
/// パッケージ別 1 autosave (最新進捗)。
fn autosave_path(app: &tauri::AppHandle, pkg_dir: &Path) -> Option<PathBuf> {
    Some(saves_dir(app)?.join(save_file_name(&package_save_stem(pkg_dir), None)))
}

/// 手動セーブスロットのパス (spec 07 Phase D): `saves/<ハッシュ>_slot{n}.yaml`。
/// autosave と同じ器 (SessionSave) を別名で書くだけ — 「気に入ったシーン」の凍結点。
fn slot_save_path(app: &tauri::AppHandle, pkg_dir: &Path, slot: u8) -> Option<PathBuf> {
    Some(saves_dir(app)?.join(save_file_name(&package_save_stem(pkg_dir), Some(slot))))
}

/// package_path (repo 相対 or 絶対) を正規化済み絶対パスへ解決する
/// (セーブのハッシュ・パッケージロードの起点。`..` は asset protocol が拒否するので畳む)。
fn resolve_pkg_dir(rel: &str) -> PathBuf {
    let p = Path::new(rel);
    let dir = if p.is_absolute() { PathBuf::from(rel) } else { repo_root().join(rel) };
    normalize_path(&dir)
}

/// 手動セーブスロット一覧の 1 項目 (スロットダイアログ表示用、spec 07 Phase D)。
#[derive(Serialize)]
struct SlotView {
    /// スロット番号 (1..=SAVE_SLOTS)。
    slot: u8,
    /// セーブが存在するか (false なら空きスロット、以下のメタは零値)。
    exists: bool,
    /// セーブ時点のターン数。
    turn: u32,
    /// 保存日時 (file mtime, epoch ms)。frontend が locale 表示する。取れなければ None。
    saved_at_ms: Option<u64>,
    /// 直前の語りの冒頭 (シーン識別の手がかり。「気に入ったシーン」を探す目印)。
    snippet: String,
}

/// 語りの冒頭をスロット一覧用に整形する (60 字 + …。改行は空白へ、char 境界安全)。
fn narration_snippet(s: &str) -> String {
    let t = normalize(s).replace('\n', " ");
    let t = t.trim();
    let mut out: String = t.chars().take(60).collect();
    if t.chars().count() > 60 {
        out.push('…');
    }
    out
}

/// スロット 1 本の view を作る。読めない/版不一致は「空き」扱い (寛容 — autosave_turn と同基準)。
fn slot_view(app: &tauri::AppHandle, pkg_dir: &Path, slot: u8) -> SlotView {
    let path = slot_save_path(app, pkg_dir, slot);
    let loaded = path.as_deref().and_then(|p| load_session(p).ok());
    match loaded {
        Some(save) => SlotView {
            slot,
            exists: true,
            turn: save.state.turn,
            saved_at_ms: path
                .as_deref()
                .and_then(|p| std::fs::metadata(p).ok())
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64),
            snippet: narration_snippet(&save.last_narration),
        },
        None => SlotView { slot, exists: false, turn: 0, saved_at_ms: None, snippet: String::new() },
    }
}

/// 却下理由の表示言語。`LOREKEEL_LANG=en` (旧 `KATARIBE_LANG` も可) で英語、既定は日本語 (CLI と同値)。
fn lang_from_env() -> Lang {
    match harness::env_var("LANG").as_deref() {
        Some("en") | Some("En") | Some("EN") => Lang::En,
        _ => Lang::Ja,
    }
}

/// narration の literal `\n` を実改行へ正規化する (failures #16。提示層の責務、正本は触らない)。
fn normalize(s: &str) -> String {
    s.replace("\\n", "\n")
}

/// `viewer` = この view を見るプレイヤーの操作 entity (spec 23 Phase B で宛先別化)。
/// 単騎は常に主人公。多人数では participants の peer_id→entity_id で解決し、
/// **secret 属性は viewer 本人の分だけ通す** (spec 06 の「本人」を引数化しただけ —
/// フィルタは DTO 段階 = ネットに乗る前に落とす。frontend で隠すのは秘匿ではない)。
fn state_view(
    state: &GameState,
    scenario: &Scenario,
    history: &[TurnLog],
    viewer: &str,
) -> StateView {
    // stat / skill / 所持物 のいずれかを持つ entity の和集合。
    let ids: std::collections::BTreeSet<&String> = state
        .entities
        .keys()
        .chain(state.skills.keys())
        .chain(state.inventory.keys())
        .chain(state.attributes.keys())
        .collect();
    let entities = ids
        .into_iter()
        .map(|id| EntityView {
            id: id.clone(),
            stats: {
                // authored 宣言順 (YAML の記述順) で並べる。実行時 GameState は BTreeMap で
                // 順序を持たないので、Scenario::stat_order (initial_stats/CharacterDef.stats の
                // 記述順) を参照する。プレイヤー UI からは hidden_stats (GM は見る秘密) も
                // internal_stats (engine 帳簿) も両方隠す (プレイヤーから見れば同一 = 非表示)。
                let m = state.entities.get(id);
                let order = scenario.stat_order(id);
                let ui_hidden =
                    |k: &String| scenario.hidden_stats.contains(k) || scenario.internal_stats.contains(k);
                let mut out: Vec<StatView> = Vec::new();
                for k in &order {
                    if ui_hidden(k) {
                        continue;
                    }
                    if let Some(v) = m.and_then(|m| m.get(k)) {
                        out.push(StatView { key: k.clone(), value: *v });
                    }
                }
                // 宣言に無い runtime stat (role_assignment の帳簿等) は末尾に (BTreeMap 順で安定)。
                if let Some(m) = m {
                    for (k, v) in m {
                        if !order.contains(k) && !ui_hidden(k) {
                            out.push(StatView { key: k.clone(), value: *v });
                        }
                    }
                }
                out
            },
            skills: state
                .skills
                .get(id)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default(),
            items: state
                .inventory
                .get(id)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default(),
            attributes: {
                // stats と同じく authored 宣言順 (Scenario::attribute_order)。
                // secret 属性 (役職等, spec 06) はプレイヤー UI では **viewer 本人分のみ**
                // (他 entity 分は DTO 段階で落とす。spec 23 Phase B で「本人」を viewer 引数化)。
                // hidden 属性 (本人未知) は本人分も含め全員分落とす (当人すら知らない正体・
                // 呪いを UI が漏らさない — GM prompt だけが見る)。
                let m = state.attributes.get(id);
                let order = scenario.attribute_order(id);
                let visible = |k: &String| {
                    !scenario.hidden_attributes.contains(k)
                        && (*id == viewer || !scenario.secret_attributes.contains(k))
                };
                let mut out: Vec<StatStrView> = Vec::new();
                for k in &order {
                    if !visible(k) {
                        continue;
                    }
                    if let Some(v) = m.and_then(|m| m.get(k)) {
                        out.push(StatStrView { key: k.clone(), value: v.clone() });
                    }
                }
                if let Some(m) = m {
                    for (k, v) in m {
                        if !order.contains(k) && visible(k) {
                            out.push(StatStrView { key: k.clone(), value: v.clone() });
                        }
                    }
                }
                out
            },
            profile: if id == PLAYER {
                scenario.protagonist.profile.clone()
            } else {
                scenario
                    .characters
                    .get(id)
                    .map(|c| c.profile.clone())
                    .unwrap_or_default()
            },
        })
        .collect();
    // 隠しゴール (visible: false) は到達するまで一覧に出さない (到達で開示され ✓ 付きで現れる)。
    // DTO 自体から落とす = 提示層より手前でネタバレを断つ (when/narration を出さないのと同じ衛生)。
    let reached = scenario.reached(state);
    StateView {
        turn: state.turn,
        location: state.location.clone(),
        // 表示名 (authored title)。空なら frontend が id へフォールバック (FlagView と同じ流儀)。
        location_title: scenario
            .location(&state.location)
            .map(|l| l.title.clone())
            .unwrap_or_default(),
        // 上段の「所持品」は **viewer 本人の物** (spec 23: マルチではゲストは自分の操作キャラの
        // 所持品を見る。単騎は viewer=player で従来どおり)。他 entity の所持は登場人物ブロックに出る。
        inventory: state
            .inventory
            .get(viewer)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default(),
        flags: state
            .flags
            .iter()
            // プレイヤー UI からは hidden_flags (GM は見る秘密) も internal_flags (engine 帳簿) も
            // 両方隠す (プレイヤーから見れば同一 = 非表示)。
            .filter(|(k, v)| {
                **v && !scenario.hidden_flags.contains(*k) && !scenario.internal_flags.contains(*k)
            })
            .map(|(k, _)| {
                // 真化ターン (正本) と chronicle (経緯ログ) を join して「何をして立ったか」を出す。
                let turn = state.flag_turns.get(k).copied();
                let cause = turn.and_then(|n| {
                    history.iter().find(|log| log.turn == n).map(|log| log.summary.clone())
                });
                FlagView {
                    key: k.clone(),
                    title: scenario.flag_titles.get(k).cloned().unwrap_or_default(),
                    turn,
                    cause,
                }
            })
            .collect(),
        entities,
        goal_reached: is_goal(state, scenario),
        goals: scenario
            .goals
            .iter()
            .filter(|g| g.visible || reached.as_deref() == Some(g.id.as_str()))
            .map(|g| GoalView { id: g.id.clone(), title: g.title.clone(), hint: g.hint.clone() })
            .collect(),
        reached_goal: reached,
        party: scenario.party.iter().cloned().collect(),
    }
}

// =============================================================================
// Tauri commands
// =============================================================================

/// パッケージ一覧の1項目 (GUI のフォルダ一覧表示用)。frontend が localStorage に持つパスごとに作る。
#[derive(Serialize)]
struct PackageEntry {
    /// localStorage が保持するパス (repo root 相対 or 絶対)。
    path: String,
    title: String,
    description: String,
    /// プレイ可能か (manifest が読めれば true。単発・campaign-entry 双方対応)。読込エラー時のみ false。
    playable: bool,
    /// package.yaml が読めない等のエラー (一覧から外さず理由を表示する)。
    error: Option<String>,
    /// オートセーブが在ればその時点のターン数 (「続きから (turn N)」の提示素。無ければ None)。
    autosave_turn: Option<u32>,
    /// 手動セーブスロット (spec 07 Phase D) が 1 つでも在るか (パッケージ削除時の確認に使う)。
    has_slots: bool,
    /// 出所メタ (spec 17) が在れば取得元サイトと書庫 id。サイトタブの「取得済み」判定に使う
    /// (同じ配布物を `_2` で二重取得させない)。手動配置・自作は None = 判定の対象外。
    source_site: Option<String>,
    source_id: Option<String>,
}

/// localStorage 由来のパス列について、各 `package.yaml` の manifest を読み一覧 view を返す。
/// entry は解決しない (一覧は title/description だけ要る、campaign パッケージも一覧には出す)。
#[tauri::command]
async fn list_packages(app: tauri::AppHandle, paths: Vec<String>) -> Vec<PackageEntry> {
    // spec 17 rev2 A-3: 更新スワップのクラッシュ残骸を掃除 (tmp 削除 / .bak 自動復旧)。
    // 書庫取得物の置き場 (app_data/packages) だけを走査する (repo 同梱・手動配置は触らない)。
    // **更新中はしない**: `.update_tmp_*` は残骸と展開中の staging を名前で区別できないので、
    // 更新の最中に一覧を開くと自分の staging を消してしまう (旧は復旧されるが更新が落ちる)。
    if !UPDATING.load(std::sync::atomic::Ordering::Acquire) {
        if let Ok(data_dir) = app.path().app_data_dir() {
            update::cleanup_leftovers(&data_dir.join("packages"));
        }
    }
    paths
        .into_iter()
        .map(|p| {
            let dir = resolve_pkg_dir(&p);
            // オートセーブの有無 (spec 07 Phase C)。読めない/版不一致は「続き無し」扱い (寛容)。
            let autosave_turn = autosave_path(&app, &dir)
                .and_then(|sp| load_session(&sp).ok())
                .map(|s| s.state.turn);
            // 手動スロット (Phase D) の有無 (存在チェックのみ = 5 本 parse しない)。
            let has_slots = (1..=SAVE_SLOTS)
                .any(|n| slot_save_path(&app, &dir, n).is_some_and(|sp| sp.exists()));
            // 出所メタ (spec 17)。無ければ手動配置 = 更新機構も取得済み判定も触らない。
            let meta = update::read_source_meta(&dir);
            let (source_site, source_id) = meta
                .map(|m| (Some(m.site_url), Some(m.id)))
                .unwrap_or((None, None));
            match read_manifest(&dir) {
                Ok(m) => {
                    // 単発シナリオも campaign-entry も playable (new_game が entry を分岐)。
                    let playable = true;
                    PackageEntry {
                        path: p,
                        title: m.title,
                        description: m.description,
                        playable,
                        error: None,
                        autosave_turn,
                        has_slots,
                        source_site,
                        source_id,
                    }
                }
                Err(e) => PackageEntry {
                    path: p.clone(),
                    title: p,
                    description: String::new(),
                    playable: false,
                    error: Some(e.to_string()),
                    autosave_turn: None,
                    has_slots,
                    source_site,
                    source_id,
                },
            }
        })
        .collect()
}

/// パッケージのセーブ (autosave + 手動スロット全部) を削除する (一覧から外す時の孤児掃除)。
/// セーブは `app_data/saves/` のファイルなので、localStorage の一覧からパスを消すだけでは
/// 残り続けて溜まる。frontend が削除確認の上で呼ぶ。
/// 1 つでも削除したら true、元々無ければ false (どちらも成功)。
#[tauri::command]
fn delete_autosave(app: tauri::AppHandle, package_path: String) -> Result<bool, String> {
    let dir = resolve_pkg_dir(&package_path);
    let mut targets: Vec<PathBuf> = Vec::new();
    targets.push(autosave_path(&app, &dir).ok_or("アプリデータフォルダを解決できない")?);
    for n in 1..=SAVE_SLOTS {
        if let Some(p) = slot_save_path(&app, &dir, n) {
            targets.push(p);
        }
    }
    let mut removed = false;
    for p in targets {
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| format!("セーブの削除に失敗: {e}"))?;
            removed = true;
        }
    }
    Ok(removed)
}

/// LLM 接続設定の view (設定ダイアログの AIモデルタブ用)。ローカル app ゆえ api_key も返す
/// (ユーザー自身の鍵を編集できるようにする)。
#[derive(Serialize)]
struct LlmConfigView {
    base_url: String,
    model: String,
    api_key: String,
    /// tool-use (function calling) を使うか。さくら等 tool_choice 非対応サーバはオフにする。
    use_tools: bool,
    /// 思考の深さ (`LLM_EFFORT`)。**空 = 未設定 = 送らない**。値は low|medium|high|xhigh|max。
    /// GM だけに効く (要約・編集のプロファイルは `profile_overrides` が effort:None を明示)。
    effort: String,
    /// 出力上限 (`LLM_MAX_TOKENS`)。**空 = 未設定 = llm_client の既定 4096**。
    /// 既定値を frontend に焼かない (`timeout_secs` の「0 は既定」と同じ流儀)。
    max_tokens: String,
}

/// `LLM_USE_TOOLS` を解釈する (既定 true。"false"/"0"/"no"/"off" のみ false)。config.rs と同基準。
fn parse_use_tools() -> bool {
    std::env::var("LLM_USE_TOOLS")
        .ok()
        .map(|v| !matches!(v.trim().to_ascii_lowercase().as_str(), "false" | "0" | "no" | "off"))
        .unwrap_or(true)
}

/// 現在の LLM 設定 (プロセス env = 起動時 .env 由来) を返す。AIモデルタブの初期値。
#[tauri::command]
fn get_llm_config() -> LlmConfigView {
    let opt = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    LlmConfigView {
        // 既定を焼き込まない (2026-08-20 ユーザーFB): 旧既定 gpt-4o-mini が「これが使える」
        // という誤解を生んだ (一般の受領者は AI を無料と思っていることが多い)。未設定は空欄 —
        // 空のままゲームを始めれば from_env が「設定 → AIモデル で〜」と言う。
        base_url: opt("LLM_BASE_URL").unwrap_or_default(),
        model: opt("LLM_MODEL").unwrap_or_default(),
        api_key: std::env::var("LLM_API_KEY").unwrap_or_default(),
        use_tools: parse_use_tools(),
        effort: opt("LLM_EFFORT").unwrap_or_default(),
        max_tokens: opt("LLM_MAX_TOKENS").unwrap_or_default(),
    }
}

/// 保存前に `LLM_EFFORT` / `LLM_MAX_TOKENS` の値を検める (純粋・テスト可)。
///
/// **書く前に弾くのが要点** — 不正な effort を .env に書くと `LlmConfig::from_env` が
/// Config エラーを返し、**次にゲームを始めようとした人が「設定できたのに始められない」**
/// に落ちる。設定 UI から自分の首を絞められる経路を作らない。空文字はどちらも「未設定」
/// (`env_opt` が空を None に落とすので、行を消さずに『送らない』を表せる)。
fn validate_llm_tuning(effort: &str, max_tokens: &str) -> Result<(), String> {
    let e = effort.trim();
    // 語彙は **llm_client の parser に委ねる** — 表をこちらへ写すと必ずずれる
    // (`x-high` の別名のような差が、UI だけ弾く形で静かに出る)。
    if !e.is_empty() {
        llm_client::Effort::parse(e).map_err(|err| err.to_string())?;
    }
    let m = max_tokens.trim();
    if !m.is_empty() {
        match m.parse::<u32>() {
            Ok(n) if n > 0 => {}
            _ => return Err(format!("出力上限 '{m}' を解釈できません (1 以上の整数)")),
        }
    }
    Ok(())
}

/// LLM 設定を更新する: プロセス env を即時差し替え (次の new_game の from_env が反映) +
/// `app_data_dir/.env` へ永続化 (再起動後も効く。配布 exe でも書ける — 旧 repo_root/.env は
/// インストール版で存在せず保存に失敗していた)。AIモデルタブの保存。
#[tauri::command]
fn set_llm_config(
    app: tauri::AppHandle,
    base_url: String,
    model: String,
    api_key: String,
    use_tools: bool,
    effort: String,
    max_tokens: String,
) -> Result<Vec<String>, String> {
    // 0) 値を検めてから書く (不正値を .env に置くと次の new_game が Config エラーで落ちる)。
    validate_llm_tuning(&effort, &max_tokens)?;
    let effort = effort.trim().to_string();
    let max_tokens = max_tokens.trim().to_string();
    // 1) プロセス env を更新 (この後の new_game が拾う)。edition 2021 ゆえ set_var は safe。
    let use_tools_s = if use_tools { "true" } else { "false" };
    std::env::set_var("LLM_BASE_URL", &base_url);
    std::env::set_var("LLM_MODEL", &model);
    std::env::set_var("LLM_API_KEY", &api_key);
    std::env::set_var("LLM_USE_TOOLS", use_tools_s);
    // **空文字で上書きするのが「未設定」の表し方** — env_opt が空を None に落とすので、
    // .env の行を消さずに「送らない」を表せる (upsert_env に行削除の機能は無い)。
    std::env::set_var("LLM_EFFORT", &effort);
    std::env::set_var("LLM_MAX_TOKENS", &max_tokens);
    // 2) app_data_dir/.env に永続化 (再起動後も効く)。親フォルダは初回に作る。
    let updates = [
        ("LLM_BASE_URL".to_string(), base_url),
        ("LLM_MODEL".to_string(), model),
        ("LLM_API_KEY".to_string(), api_key),
        ("LLM_USE_TOOLS".to_string(), use_tools_s.to_string()),
        ("LLM_EFFORT".to_string(), effort),
        ("LLM_MAX_TOKENS".to_string(), max_tokens),
    ];
    let store_warnings = persist_config(&app, &updates)?;
    // 3) 組み合わせの警告を返す (`LlmConfig::warnings`)。**この呼び出しが production 初**
    //    — 守り自体は spec 12 Phase B から在ったのにテストからしか呼ばれておらず、
    //    「思考が本文を食い潰す」も「effort + temperature で 400」も人に届いていなかった。
    //    設定を書き換えた直後がこれを見せる唯一の適時。
    //    spec 34: 鍵を資格情報ストアに置けず .env へ退避したときも同じ経路で言う。
    let mut warnings = store_warnings;
    warnings.extend(llm_client::LlmConfig::from_env().map(|c| c.warnings()).unwrap_or_default());
    Ok(warnings)
}

/// あらすじ要約用 LLM 設定の view (spec 10)。enabled=false なら GM と同じ client を共用する。
#[derive(Serialize)]
struct SummaryLlmConfigView {
    base_url: String,
    model: String,
    api_key: String,
    /// base_url か model のどちらかが設定されていれば true (summary_from_env の有効判定と同基準)。
    enabled: bool,
    /// 要約 1 回のタイムアウト秒 (`SUMMARY_LLM_TIMEOUT_SECS`)。**0 = 未設定 = harness の既定**
    /// (`SYNOPSIS_TIMEOUT_SECS` = 60)。画像生成の `timeout_secs: None` と同じ「0 は既定」流儀で、
    /// 既定値を frontend に焼かない (既定は harness 側の単一定義)。
    timeout_secs: u64,
}

/// 直前の語りを何ターン分そのまま GM に渡すか (`LOREKEEL_RECENT_TURNS`、2026-09-13)。
/// **0 = 未設定 = harness の既定** ([`harness::RECENT_NARRATIONS_DEFAULT`] = 3)。設定「AIモデル」タブの初期値。
#[tauri::command]
fn get_recent_turns() -> u32 {
    recent_turns_setting(harness::env_var("RECENT_TURNS").as_deref())
}

/// 設定表示用の解釈 (純関数): 未設定・空・不正は 0 (= 既定を選択中)、それ以外は**選んだ値をそのまま**。
/// 実効値の解釈 (既定への丸め・上限) は harness の `parse_recent_turns` が持つ — 丸めた値を
/// 見せると「保存したのに違う数字」に映るので、表示は選んだ値、効き方は harness、と分ける。
fn recent_turns_setting(raw: Option<&str>) -> u32 {
    raw.map(str::trim).filter(|s| !s.is_empty()).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0)
}

/// 直前 K ターン逐語の K を更新する。あらすじの待ち時間 (`set_summary_timeout`) と同じ流儀 —
/// 独立した command・`0` は空を書いて harness の既定へ戻す・プロセス env にも即時反映
/// (次のターンから効く: 下げた直後の受理ターンで古い分がリングから落ちる)。
#[tauri::command]
fn set_recent_turns(app: tauri::AppHandle, turns: u32) -> Result<(), String> {
    let key = harness::env_name("RECENT_TURNS");
    let v = if turns == 0 {
        String::new()
    } else {
        turns.min(harness::RECENT_NARRATIONS_MAX as u32).to_string()
    };
    std::env::set_var(&key, &v);
    persist_config(&app, &[(key, v)]).map(|_| ())
}

/// 現在のあらすじ要約用設定を返す。設定「AIモデル」タブの初期値。
#[tauri::command]
fn get_summary_llm_config() -> SummaryLlmConfigView {
    let opt = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let base_url = opt("SUMMARY_LLM_BASE_URL");
    let model = opt("SUMMARY_LLM_MODEL");
    SummaryLlmConfigView {
        enabled: base_url.is_some() || model.is_some(),
        base_url: base_url.unwrap_or_default(),
        model: model.unwrap_or_default(),
        api_key: std::env::var("SUMMARY_LLM_API_KEY").unwrap_or_default(),
        timeout_secs: opt("SUMMARY_LLM_TIMEOUT_SECS")
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(0),
    }
}

/// 要約 1 回のタイムアウトを更新する。**プロファイル選択とは別の command** にしてある —
/// 一方を保存したときにもう一方を巻き添えで消さないため (「GM と同じ」に戻す保存は
/// `set_summary_llm_config` が全欄を空にするので、同じ command に相乗りさせると
/// タイムアウトの指定が黙って失われる)。spec 26 の「写像を凍結する」と同じ線引き。
///
/// `secs == 0` は**未設定**として空を書く = harness の既定 ([`harness::SYNOPSIS_TIMEOUT_SECS`])
/// へ戻る。上限は設けない (待つと決めるのはプレイヤー) が、UI は「その秒数だけターンが
/// 止まりうる」ことを表示する — あらすじ圧縮は今も `play_turn` を塞ぐ同期処理。
#[tauri::command]
fn set_summary_timeout(app: tauri::AppHandle, secs: u64) -> Result<(), String> {
    let v = if secs == 0 { String::new() } else { secs.to_string() };
    std::env::set_var("SUMMARY_LLM_TIMEOUT_SECS", &v);
    persist_config(&app, &[("SUMMARY_LLM_TIMEOUT_SECS".to_string(), v)]).map(|_| ())
}

/// あらすじ要約用 LLM 設定を更新する (`set_llm_config` と同経路 = プロセス env 即時 +
/// app_data/.env 永続)。**全て空 = 無効化** (GM と同じ client 共用へ戻す —
/// 空値は summary_from_env が未設定として filter する)。次の new_game/resume から効く。
#[tauri::command]
fn set_summary_llm_config(
    app: tauri::AppHandle,
    base_url: String,
    model: String,
    api_key: String,
) -> Result<(), String> {
    set_profile_llm_config(&app, "SUMMARY", base_url, model, api_key)
}

/// AI 編集用 LLM 設定 (`EDITOR_LLM_*`、spec 29 決定 10) の view。あらすじ用と同じ
/// 「base_url か model のどちらかが設定されていれば有効」判定 (`editor_from_env` と同基準)。
/// API キーは返さない (画面はプロファイル名で選ぶだけで、生の鍵を表示する欄が無い)。
#[derive(Serialize)]
struct ProfileLlmConfigView {
    base_url: String,
    model: String,
    enabled: bool,
}

/// 現在の AI 編集用設定を返す。設定「AIモデル」タブが、localStorage の選択と `.env` の
/// 実体 (Phase E までは手書きしか経路が無かった) を突き合わせるために読む。
#[tauri::command]
fn get_editor_llm_config() -> ProfileLlmConfigView {
    let opt = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let base_url = opt("EDITOR_LLM_BASE_URL");
    let model = opt("EDITOR_LLM_MODEL");
    ProfileLlmConfigView {
        enabled: base_url.is_some() || model.is_some(),
        base_url: base_url.unwrap_or_default(),
        model: model.unwrap_or_default(),
    }
}

/// AI 編集用 LLM 設定を更新する。あらすじ用と同じ機構 (`{prefix}_LLM_*` の 3 欄・全て空 =
/// GM と同じ)。`edit_assist_run` は呼び出しのたびに env を読むので**次の実行から効く**
/// (あらすじの「次の新しいゲームから」より即時)。
#[tauri::command]
fn set_editor_llm_config(
    app: tauri::AppHandle,
    base_url: String,
    model: String,
    api_key: String,
) -> Result<(), String> {
    set_profile_llm_config(&app, "EDITOR", base_url, model, api_key)
}

/// `{prefix}_LLM_{BASE_URL,MODEL,API_KEY}` の 3 欄だけを返す純関数。書く列を一箇所に固定する
/// = SUMMARY と EDITOR が互いの欄や `SUMMARY_LLM_TIMEOUT_SECS` に触らないことの根拠。
fn profile_env_updates(prefix: &str, base_url: String, model: String, api_key: String) -> Vec<(String, String)> {
    vec![
        (format!("{prefix}_LLM_BASE_URL"), base_url),
        (format!("{prefix}_LLM_MODEL"), model),
        (format!("{prefix}_LLM_API_KEY"), api_key),
    ]
}

/// プロファイル別 LLM 設定の書き込み実体 (プロセス env 即時 + 永続化。鍵は OS の資格情報ストア・他は app_data/.env = spec 34)。
fn set_profile_llm_config(
    app: &tauri::AppHandle,
    prefix: &str,
    base_url: String,
    model: String,
    api_key: String,
) -> Result<(), String> {
    let updates = profile_env_updates(prefix, base_url, model, api_key);
    for (k, v) in &updates {
        std::env::set_var(k, v);
    }
    persist_config(app, &updates).map(|_| ())
}

/// env フラグの truthy 判定 (harness::prompt::is_truthy と同基準)。`1`/`true`/`yes`/`on`。
fn env_is_truthy(v: &str) -> bool {
    matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

/// 開発者モード (LOREKEEL_DEV_MODE) が有効か。設定「開発者」タブの初期値。
/// 有効時は run_turn が GM に「テストプレイ中・`<meta: ...>` でメタ質問を受ける」旨を刷り込む。
#[tauri::command]
fn get_dev_mode() -> bool {
    harness::env_var("DEV_MODE").map(|v| env_is_truthy(&v)).unwrap_or(false)
}

/// 開発者モードを切り替える: プロセス env を即時差し替え (次の play_turn の run_turn が拾う) +
/// `app_data_dir/.env` へ永続化 (set_llm_config と同経路・#46 と同流儀=GUI 保存値が唯一の真実)。
#[tauri::command]
fn set_dev_mode(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    let v = if enabled { "true" } else { "false" };
    std::env::set_var(harness::env_name("DEV_MODE"), v);
    persist_config(&app, &[(harness::env_name("DEV_MODE"), v.to_string())]).map(|_| ())
}

/// Jev (一貫性検査 = spec 32) の鍵の view。設定「開発者」タブの初期値。
/// 他の API キー欄 (`get_summary_llm_config` の api_key) と同じく値を返す — 画面は password 欄で伏せる。
#[derive(Serialize)]
struct JevConfigView {
    account_id: String,
    api_token: String,
}

#[tauri::command]
fn get_jev_config() -> JevConfigView {
    JevConfigView {
        account_id: std::env::var("JEV_ACCOUNT_ID").unwrap_or_default(),
        api_token: std::env::var("JEV_API_TOKEN").unwrap_or_default(),
    }
}

/// Jev の鍵を書く欄を固定する純関数 (前後の空白は落とす = 貼り付けの改行で鍵が壊れない)。
/// **この 2 キーだけ**を書く — 開発者モードの ON/OFF (`LOREKEEL_DEV_MODE`) には触らない。
/// 検査が動くのは「開発者モード ON かつ 2 つとも非空」のときだけで、判定は従来どおり
/// 呼び出し側 (`play_turn` の `dev_mode_enabled` + `JevClient::from_env`) が持つ。
fn jev_env_updates(account_id: &str, api_token: &str) -> Vec<(String, String)> {
    vec![
        ("JEV_ACCOUNT_ID".to_string(), account_id.trim().to_string()),
        ("JEV_API_TOKEN".to_string(), api_token.trim().to_string()),
    ]
}

/// Jev の鍵を保存する (プロセス env 即時 + 永続化 = 開発者モードと同じ経路)。spec 34: `JEV_API_TOKEN` は
/// OS の資格情報ストアへ、`JEV_ACCOUNT_ID` (識別子で秘密ではない) は app_data/.env へ振り分けられる。
/// `JevClient::from_env` は毎ターン env を読むので**次のターンから効く**。空で保存すれば無効。
#[tauri::command]
fn set_jev_config(app: tauri::AppHandle, account_id: String, api_token: String) -> Result<(), String> {
    let updates = jev_env_updates(&account_id, &api_token);
    for (k, v) in &updates {
        std::env::set_var(k, v);
    }
    persist_config(&app, &updates).map(|_| ())
}

/// UI 設定ミラーの置き場: `app_data_dir/settings.json` (.env/saves/logs と同じ per-user)。
/// localStorage (`kataribe.*`) の耐久コピー — WebView プロファイル消失 (identifier 変更・
/// 破損) からの復元用。正本は localStorage のまま (読み取り経路は不変)。
fn ui_settings_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("settings.json"))
}

/// 保存済みの UI 設定スナップショットを返す (不在・壊れは None)。frontend が起動時に呼び、
/// localStorage が空 (新プロファイル) のときだけ復元する。
#[tauri::command]
fn load_ui_settings(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let path = ui_settings_path(&app).ok_or_else(|| "app_data_dir を解決できない".to_string())?;
    Ok(settings_store::read_valid(&path))
}

/// UI 設定スナップショットを保存する (検証 → tmp→rename の原子書き込み)。frontend の
/// write-through ミラー (localStorage 変更の debounce 後) が呼ぶ。
#[tauri::command]
fn save_ui_settings(app: tauri::AppHandle, json: String) -> Result<(), String> {
    settings_store::validate(&json)?;
    let path = ui_settings_path(&app).ok_or_else(|| "app_data_dir を解決できない".to_string())?;
    settings_store::write_atomic(&path, &json)
}

/// 登録モデルの鍵を取り寄せる (spec 34)。設定ダイアログを開いたときに呼ぶ。ストアに無い id は含めない。
#[tauri::command]
fn get_profile_secrets(ids: Vec<String>) -> Result<std::collections::BTreeMap<String, String>, String> {
    secret_store::get_profile_secrets(&secret_store::KeyringStore::new(), &ids)
}

/// 登録モデルの鍵を保存する (空は削除)。失敗したら Err — frontend は localStorage への退避に切り替える。
#[derive(Deserialize)]
struct ProfileSecret {
    id: String,
    key: String,
}

#[tauri::command]
fn set_profile_secrets(entries: Vec<ProfileSecret>) -> Result<(), String> {
    let pairs: Vec<(String, String)> = entries.into_iter().map(|e| (e.id, e.key)).collect();
    secret_store::set_profile_secrets(&secret_store::KeyringStore::new(), &pairs)
}

#[tauri::command]
fn delete_profile_secrets(ids: Vec<String>) -> Result<(), String> {
    secret_store::delete_profile_secrets(&secret_store::KeyringStore::new(), &ids)
}

/// 鍵の保存状態 (spec 34)。`fallback_keys` = 資格情報ストアが使えず `.env` に平文で退避している鍵。
/// **真実は `.env` から数える** (状態を別に持つと file とずれる)。
#[derive(Serialize)]
struct SecretStoreStatus {
    fallback_keys: Vec<String>,
}

#[tauri::command]
fn secret_store_status(app: tauri::AppHandle) -> SecretStoreStatus {
    let fallback_keys = config_env_path(&app).map(|p| secret_store::fallback_keys(&p)).unwrap_or_default();
    SecretStoreStatus { fallback_keys }
}

/// 保存した API キーをすべて消す (spec 34)。6 つの env 鍵 + 渡された登録モデルの鍵を
/// ストアから消し、プロセス env を空にし、`.env` に空行を書く (退避していた平文もこれで消える)。
#[tauri::command]
fn delete_all_secrets(app: tauri::AppHandle, profile_ids: Vec<String>) -> Result<(), String> {
    let updates: Vec<(String, String)> =
        secret_store::SECRET_ENV_KEYS.iter().map(|k| (k.to_string(), String::new())).collect();
    for (k, _) in &updates {
        std::env::set_var(k, "");
    }
    let warnings = persist_config(&app, &updates)?;
    secret_store::delete_profile_secrets(&secret_store::KeyringStore::new(), &profile_ids)?;
    if warnings.is_empty() {
        Ok(())
    } else {
        Err(warnings.join(" / "))
    }
}

/// `.env` の書き込みの唯一の出口 (spec 34)。鍵は OS の資格情報ストアへ、鍵以外は `.env` へ
/// 振り分ける ([`secret_store::persist_env`])。返り値は警告 (ストアが使えず `.env` へ退避した鍵)。
/// **警告は必ず stderr にも出す** — 返り値を捨てる command があるので、ここで黙らせない
/// (failures #98 の一族)。画面側の真実は `secret_store_status` が `.env` から数える。
fn persist_config(app: &tauri::AppHandle, updates: &[(String, String)]) -> Result<Vec<String>, String> {
    let path = config_env_path(app).ok_or_else(|| "app_data_dir を解決できない".to_string())?;
    let warnings = secret_store::persist_env(&secret_store::KeyringStore::new(), &path, updates)
        .map_err(|e| format!(".env の保存に失敗: {e}"))?;
    for w in &warnings {
        eprintln!("[secret_store] {w}");
    }
    Ok(warnings)
}

/// `.env` の指定キーを upsert する (テスト用。production の書き込みは [`persist_config`] を通す)。
#[cfg(test)]
fn upsert_env(path: &Path, updates: &[(String, String)]) -> std::io::Result<()> {
    secret_store::rewrite_env(path, updates, &[])
}

// =============================================================================
// 配布サイト「Kataribe 書庫」統合 (spec 05 Phase C)
// =============================================================================

/// 書庫 API `/api/packages` の一覧 1 項目 (サーバ応答の写し。outcast Spec 23)。
/// 必須フィールドで受ける — 形が合わなければ沈黙の空欄でなくエラーにする (寛容な
/// deserialize は失敗を隠す)。サーバ側の追加フィールドは serde が黙って無視する。
#[derive(Serialize, Deserialize)]
struct RemotePackage {
    id: String,
    title: String,
    description: String,
    category: String,
    /// 性・流血描写の自己申告。倫理制約の強い LLM ではプレイできない可能性の目印。
    is_mature: bool,
    file_size: i64,
    uploader_display_name: String,
    download_count: i64,
    avg_rating: Option<f64>,
    review_count: i64,
    /// 作者が納本時に自己申告する対応 Kataribe バージョン (例 "v0.2.0")。未申告なら None
    /// (Option ゆえ古い版の書庫や未申告パッケージでも deserialize は通る)。
    kataribe_version: Option<String>,
    /// 配布物 (正規化済み zip) の sha256 (spec 17 機構②)。install 時の一致検証と
    /// 更新検知の一次ソース。未対応の古い書庫/自前サーバは None (更新検知は静かに無効)。
    #[serde(default)]
    sha256: Option<String>,
    /// 配布物の差し替え日時 (ISO8601)。更新バッジの hover 表示に使う人間値
    /// (版番号はサーバに無い = manifest 非 parse 原則の維持。spec 17 表示設計)。
    #[serde(default)]
    file_updated_at: Option<String>,
}

/// 書庫の一覧応答 (items + ページネーション)。
#[derive(Serialize, Deserialize)]
struct RemoteList {
    items: Vec<RemotePackage>,
    total: i64,
    page: i64,
    page_size: i64,
}

/// サイト URL を検証して正規形 (末尾スラッシュなし) に整える。
fn normalize_site_url(site_url: &str) -> Result<String, String> {
    let base = site_url.trim().trim_end_matches('/').to_string();
    if base.starts_with("http://") || base.starts_with("https://") {
        Ok(base)
    } else {
        Err("サイト URL は http:// または https:// で始めてください".to_string())
    }
}

/// 書庫クライアント (一覧 fetch / zip DL 共用)。呼び出しはユーザー操作の頻度なので都度生成。
fn site_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .connect_timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("HTTP クライアントの初期化に失敗: {e}"))
}

/// 配布サイトのパッケージ一覧を取得する (無認証の公開 API)。
/// q/category/sort は空文字なら送らない (サーバ既定 = 全件・新着順)。
#[tauri::command]
async fn fetch_site_packages(
    site_url: String,
    page: Option<i64>,
    q: Option<String>,
    category: Option<String>,
    sort: Option<String>,
) -> Result<RemoteList, String> {
    let base = normalize_site_url(&site_url)?;
    let mut query: Vec<(&str, String)> = vec![("page", page.unwrap_or(1).max(1).to_string())];
    if let Some(v) = q.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        query.push(("q", v));
    }
    if let Some(v) = category.filter(|s| !s.is_empty()) {
        query.push(("category", v));
    }
    if let Some(v) = sort.filter(|s| !s.is_empty()) {
        query.push(("sort", v));
    }
    let res = site_client()?
        .get(format!("{base}/api/packages"))
        .query(&query)
        .send()
        .await
        .map_err(|e| format!("配布サイトに接続できません: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("配布サイトがエラーを返しました: {}", res.status()));
    }
    res.json::<RemoteList>()
        .await
        .map_err(|e| format!("一覧の形式が読めません (配布サイトではない URL の可能性): {e}"))
}

/// アプリ更新情報 API (`GET /api/app`) の応答。必要なフィールドだけ拾い残りは無視。
#[derive(Deserialize)]
struct AppInfo {
    /// 配布が有効か (サーバがリリースを取り下げていれば false → 通知しない)。
    #[serde(default)]
    available: bool,
    /// 配布サイトの最新版タグ。例 "v0.3.3"。
    #[serde(default)]
    version: String,
}

/// フロントへ返す更新判定 (表示は提示層が決める)。
#[derive(Serialize)]
struct AppUpdateStatus {
    /// 現在版が配布版より古く、かつ配布が有効なら true (= 「最新版があります」を出す)。
    update_available: bool,
    /// 配布サイトの最新版 (表示用)。例 "v0.3.3"。
    latest_version: String,
}

/// "v0.3.3" / "0.3.3" 等を数値成分列 `[0, 3, 3]` へ。`v`/`V` 前置は剥がし、各成分は
/// 先頭の連続する数字だけを採る (`3-rc1` → 3)。非数値・欠損は 0 扱いで比較を壊さない。
fn parse_version(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split('.')
        .map(|p| {
            let digits: String = p.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u64>().unwrap_or(0)
        })
        .collect()
}

/// `latest` が `current` より新しいか。成分ごとに数値比較し、長さ違いは 0 埋め
/// (`0.3` と `0.3.0` は同値)。純関数 = PoC でテストする更新判定の核。
fn is_newer(latest: &str, current: &str) -> bool {
    let (a, b) = (parse_version(latest), parse_version(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

/// 配布サイトの最新版を問い合わせ、現在版 (git タグ = フロントの `__APP_VERSION__`) と比較する。
/// `current_version` が空 (タグ無しの開発ビルド) の時は判定不能 = 通知しない。
/// オフライン/未設定サイトはエラーを返すのでフロントが静かに握り潰す (更新通知は非必須)。
#[tauri::command]
async fn fetch_app_update(
    site_url: String,
    current_version: String,
) -> Result<AppUpdateStatus, String> {
    let base = normalize_site_url(&site_url)?;
    let res = site_client()?
        .get(format!("{base}/api/app"))
        .send()
        .await
        .map_err(|e| format!("配布サイトに接続できません: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("配布サイトがエラーを返しました: {}", res.status()));
    }
    let info = res
        .json::<AppInfo>()
        .await
        .map_err(|e| format!("更新情報の形式が読めません: {e}"))?;
    let update_available = info.available
        && !current_version.trim().is_empty()
        && is_newer(&info.version, &current_version);
    Ok(AppUpdateStatus {
        update_available,
        latest_version: info.version,
    })
}

/// 取得結果 (packagePaths へ登録する絶対パス + 表示用 title)。
#[derive(Serialize)]
struct InstalledPackage {
    path: String,
    title: String,
    /// 出所メタ (spec 17) を書けなかったときの理由。パッケージは使えるが**更新検知が効かない**
    /// (「更新あり」バッジが永久に出ない) ので、eprintln だけで済ませず frontend がトーストへ
    /// (failures #98 の棚卸し)。正常時は None。
    warning: Option<String>,
}

/// DL 受入上限 — サーバのファイル上限 100MB + 余裕 (無限ストリームへの蓋)。
const MAX_DOWNLOAD_BYTES: u64 = 110 * 1024 * 1024;

/// パッケージ zip を `tmp` へストリーム DL する (新規取得・更新の共用)。上限超過で即中断。
async fn download_package_zip(base: &str, id: &str, tmp: &Path) -> Result<(), String> {
    let mut res = site_client()?
        .get(format!("{base}/api/packages/{id}/download"))
        .send()
        .await
        .map_err(|e| format!("配布サイトに接続できません: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("ダウンロードに失敗しました: {}", res.status()));
    }
    let mut out =
        std::fs::File::create(tmp).map_err(|e| format!("一時ファイルを作成できません: {e}"))?;
    let mut written: u64 = 0;
    while let Some(chunk) = res
        .chunk()
        .await
        .map_err(|e| format!("ダウンロード中に切断されました: {e}"))?
    {
        written += chunk.len() as u64;
        if written > MAX_DOWNLOAD_BYTES {
            return Err("ファイルが大きすぎます (110MB 超)".to_string());
        }
        std::io::Write::write_all(&mut out, &chunk)
            .map_err(|e| format!("一時ファイルへの書き込みに失敗: {e}"))?;
    }
    Ok(())
}

/// 配布サイトからパッケージ zip を DL し、検証・展開して packages 置き場に据える。
/// 展開先は `app_data_dir/packages/<フォルダ名>` (spec 07 saves と同じ流儀 — repo を汚さず、
/// 配布 zip の差し替えでも消えない)。zip 検証は `site::extract_package_zip`
/// (クライアント側でも zip slip 遮断 = サーバを信用しない二層)。
#[tauri::command]
async fn install_site_package(
    app: tauri::AppHandle,
    site_url: String,
    id: String,
    sha256: Option<String>,
) -> Result<InstalledPackage, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("アプリデータ置き場を解決できません: {e}"))?;
    install_from_site(&site_url, &id, sha256.as_deref(), &data_dir).await
}

/// install_site_package の本体 (Tauri 非依存 = 実サーバ相手の統合テストが書ける)。
/// `expected_sha256` はサーバ申告 (一覧の `RemotePackage.sha256`、spec 17 rev2 A-1) —
/// Some なら受信バイト列の自前計算と一致検証し、不一致は DL 破損として中止する
/// (壊れた基準を SourceMeta に記録すると更新検知が恒常的に狂うため)。None (古い書庫) は
/// 検証なしで自前計算値を記録する。
async fn install_from_site(
    site_url: &str,
    id: &str,
    expected_sha256: Option<&str>,
    data_dir: &Path,
) -> Result<InstalledPackage, String> {
    let base = normalize_site_url(site_url)?;
    // id は URL 片に乗る。UUID の字種 (hex + ハイフン) のみ許す。
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err("不正なパッケージ id です".to_string());
    }

    let packages_dir = data_dir.join("packages");
    let dl_dir = data_dir.join("downloads");
    std::fs::create_dir_all(&packages_dir).map_err(|e| format!("展開先を作成できません: {e}"))?;
    std::fs::create_dir_all(&dl_dir).map_err(|e| format!("一時置き場を作成できません: {e}"))?;
    let tmp = dl_dir.join(format!("{id}.zip.part"));

    // --- DL (ストリームで一時ファイルへ。上限超過で即中断) ---
    if let Err(e) = download_package_zip(&base, id, &tmp).await {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    // --- 受信バイト列の指紋 (spec 17 rev2 A-1) ---
    // サーバ申告 (一覧の sha256) と一致検証してから基準として採用する。不一致 = DL 破損。
    let content_hash = match update::sha256_file(&tmp) {
        Ok(h) => h,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("ダウンロードの検証に失敗: {e}"));
        }
    };
    if let Some(expected) = expected_sha256 {
        if !expected.eq_ignore_ascii_case(&content_hash) {
            let _ = std::fs::remove_file(&tmp);
            return Err("ダウンロードが破損しています (ハッシュ不一致)。もう一度お試しください".to_string());
        }
    }

    // --- 検証 + 展開 (同期 IO/CPU なので blocking プールへ) ---
    let tmp2 = tmp.clone();
    let pk2 = packages_dir.clone();
    let extracted = tokio::task::spawn_blocking(move || site::extract_package_zip(&tmp2, &pk2))
        .await
        .map_err(|e| format!("展開タスクの実行に失敗: {e}"));
    let _ = std::fs::remove_file(&tmp); // 一時 zip は常に破棄
    let installed = extracted??;

    // --- 受領側検証の入口: manifest が読めるか (深い検証は new_game 時の validate) ---
    let mut warning: Option<String> = None;
    match read_manifest(&installed) {
        Ok(m) => {
            // --- 出所メタ (spec 17 機構①): 更新検知・編集検知の基準をフォルダ自身に記録。
            // 書けなくてもパッケージは使える (更新だけ効かない) = 非致命の警告どまり — ただし
            // 返りの `warning` に載せて frontend が見せる (黙ると更新が来ないことに気づけない)。
            match update::tree_hash(&installed) {
                Ok(tree) => {
                    let meta = update::SourceMeta {
                        site_url: base.clone(),
                        id: id.to_string(),
                        version: (!m.version.trim().is_empty()).then(|| m.version.clone()),
                        content_hash,
                        tree_hash: tree,
                        installed_at_unix: std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0),
                    };
                    if let Err(e) = update::write_source_meta(&installed, &meta) {
                        let w = format!("出所メタを書けませんでした (更新検知は無効): {e}");
                        eprintln!("[警告] {w}");
                        warning = Some(w);
                    }
                }
                Err(e) => {
                    let w = format!("tree_hash を計算できませんでした (更新検知は無効): {e}");
                    eprintln!("[警告] {w}");
                    warning = Some(w);
                }
            }
            Ok(InstalledPackage {
                path: installed.to_string_lossy().into_owned(),
                title: m.title,
                warning,
            })
        }
        Err(e) => {
            // パッケージとして読めない配布物は据え置かない (一覧の恒久エラー行を作らない)。
            let _ = std::fs::remove_dir_all(&installed);
            Err(format!("パッケージとして読めません: {e}"))
        }
    }
}

// =============================================================================
// パッケージ更新 (spec 17 Phase C) — 更新検知と上書き取得
// =============================================================================

/// 「更新あり」1 件 (frontend のバッジ素材)。判定は hash の**相違**のみ (新旧の順序は無い)。
#[derive(Serialize)]
struct PackageUpdate {
    /// `packagePaths` が持つパス (frontend のキー = 表示行との突き合わせに使う)。
    path: String,
    /// 書庫のパッケージ id。
    id: String,
    /// サイト側の差し替え日時 (ISO8601)。版番号はサーバに無いので日時で示す。
    file_updated_at: Option<String>,
    /// 手元の版 (取得時 package.yaml の写し)。欠落は None → 表示は「(不明)」。
    local_version: Option<String>,
    /// 手元の取得時刻 (unix 秒)。表示の locale 変換は提示層。
    installed_at_unix: u64,
}

/// 更新完了の報告 (トースト素材)。版は人間向け表示のみで、判定には一切使わない。
#[derive(Serialize)]
struct UpdateResult {
    title: String,
    from_version: Option<String>,
    to_version: Option<String>,
    /// 出所メタを更新できなかった理由 (次回の更新検知が無効)。`InstalledPackage.warning` と同じ線。
    warning: Option<String>,
}

/// 更新の排他 (rev2 B-10): 同時に 1 件だけ。実行中は検知もスキップする
/// (スワップ中のフォルダを走査して誤判定しない)。
static UPDATING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 更新中フラグの RAII ガード (どの return でも必ず降りる)。
struct UpdateGuard;
impl UpdateGuard {
    /// 取れなければ None (既に別の更新が進行中)。
    fn acquire() -> Option<Self> {
        UPDATING
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::AcqRel,
                std::sync::atomic::Ordering::Acquire,
            )
            .ok()
            .map(|_| UpdateGuard)
    }
}
impl Drop for UpdateGuard {
    fn drop(&mut self) {
        UPDATING.store(false, std::sync::atomic::Ordering::Release);
    }
}

/// 書庫の詳細 (`GET /api/packages/{id}`) を引く。更新検知・更新取得の共通経路。
async fn fetch_package_detail(base: &str, id: &str) -> Result<RemotePackage, String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err("不正なパッケージ id です".to_string());
    }
    let res = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .connect_timeout(std::time::Duration::from_secs(8))
        .build()
        .map_err(|e| format!("HTTP クライアントの初期化に失敗: {e}"))?
        .get(format!("{base}/api/packages/{id}"))
        .send()
        .await
        .map_err(|e| format!("配布サイトに接続できません: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("配布サイトがエラーを返しました: {}", res.status()));
    }
    res.json::<RemotePackage>()
        .await
        .map_err(|e| format!("詳細の形式が読めません: {e}"))
}

/// 公式書庫の**同一実体を指すホスト名**。2026-08-28 の改名で `lorekeel.outcasts.jp` を足し、
/// 旧 `kataribe.outcasts.jp` は退役させていない (同じ DB を配っている — 実測で両方が同一の
/// `/api/packages` を返すことを確認済み)。
///
/// **これが要る理由**: 既定サイトを新ホストへ替えると、旧ホストから取得した出所メタを持つ
/// パッケージは [`meta_matches_site`] が偽になり、**更新照会もサイトタブの「取得済み」判定も
/// 沈黙で止まる** (照会の失敗は仕様上すべて沈黙 = 誰も気づけない)。設定を手で新ホストへ
/// 移した人にも同じことが起きる。
///
/// **SSRF 姿勢は変わらない** — この別名が効くのは「照会するかどうか」の判断だけで、
/// 実際の接続先は常にユーザーが設定した `normalized_site` の方 (`check_package_updates` /
/// `update_site_package` はどちらも `base` へ出る)。
///
/// **frontend にも同じ表がある** (`app/src/stores/game.ts` の `ARCHIVE_ALIASES`) — サイトタブの
/// 「取得済み」判定が localStorage の設定値と突き合わせるため。増やすときは両方触ること。
const ARCHIVE_ALIASES: [&str; 2] =
    ["https://kataribe.outcasts.jp", "https://lorekeel.outcasts.jp"];

/// 別名を正規形へ畳む。**完全一致の表引き**であって置換ではない — `kataribe.outcasts.jp.evil.example`
/// のような接尾辞細工はどの別名とも一致しないのでそのまま返り、従来どおり弾かれる。
fn canonical_site(normalized: &str) -> &str {
    if ARCHIVE_ALIASES.contains(&normalized) {
        ARCHIVE_ALIASES[1]
    } else {
        normalized
    }
}

/// 出所メタが「いま設定中のサイト由来」かを判定する (rev2 A-4 SSRF 遮断)。
/// 一致する時だけネットワークに出る — 細工メタを手動配置されても照会先はユーザー自身が
/// 登録したサイトだけ (`open_external_url` の原則と同じ)。
/// 公式書庫の 2 ホストは同一実体として扱う ([`ARCHIVE_ALIASES`])。
fn meta_matches_site(meta: &update::SourceMeta, normalized_site: &str) -> bool {
    canonical_site(meta.site_url.trim_end_matches('/')) == canonical_site(normalized_site)
}

/// `packagePaths` の各フォルダについて更新の有無を照会する (spec 17 機構③)。
///
/// **失敗はすべて沈黙** (rev2 B-8): オフライン・404・5xx・パース失敗はその項目について
/// 何も主張せず、単に結果に載せない。検知は best-effort であり、一覧を壊さない。
#[tauri::command]
async fn check_package_updates(site_url: String, paths: Vec<String>) -> Vec<PackageUpdate> {
    // 更新の実行中は走査しない (スワップ中のフォルダを見て誤判定しない)。
    if UPDATING.load(std::sync::atomic::Ordering::Acquire) {
        return Vec::new();
    }
    let Ok(base) = normalize_site_url(&site_url) else {
        return Vec::new();
    };
    // メタが在り、かつ現在のサイト由来のものだけを照会対象にする。
    let targets: Vec<(String, update::SourceMeta)> = paths
        .into_iter()
        .filter_map(|p| {
            let meta = update::read_source_meta(&resolve_pkg_dir(&p))?;
            meta_matches_site(&meta, &base).then_some((p, meta))
        })
        .collect();

    // 並列照会 (件数はユーザーの登録数 = 高々数十)。
    let mut tasks = Vec::with_capacity(targets.len());
    for (path, meta) in targets {
        let base = base.clone();
        tasks.push(tokio::spawn(async move {
            let remote = fetch_package_detail(&base, &meta.id).await.ok()?;
            let server_hash = remote.sha256?; // 未対応の書庫 → 検知は静かに無効
            (!server_hash.eq_ignore_ascii_case(&meta.content_hash)).then_some(PackageUpdate {
                path,
                id: meta.id,
                file_updated_at: remote.file_updated_at,
                local_version: meta.version,
                installed_at_unix: meta.installed_at_unix,
            })
        }));
    }
    let mut out = Vec::new();
    for t in tasks {
        if let Ok(Some(u)) = t.await {
            out.push(u);
        }
    }
    out
}

/// 手元のフォルダが取得後に編集されているか (機構④ 2.)。更新前の確認ダイアログの判定材料。
/// メタが無い/計算不能は false (触らない側に倒す — 聖域は聖域のまま)。
#[tauri::command]
fn package_is_locally_edited(path: String) -> bool {
    let dir = resolve_pkg_dir(&path);
    let Some(meta) = update::read_source_meta(&dir) else {
        return false;
    };
    update::tree_hash(&dir).map(|h| h != meta.tree_hash).unwrap_or(false)
}

/// 書庫の最新版でパッケージを**同じ場所へ**上書き更新する (spec 17 機構④)。
///
/// 守りは三重: (a) プレイ中は拒否、(b) ローカル編集は frontend が確認済み (`force`)、
/// (c) スワップは失敗時に旧フォルダへ復旧。**メタの更新はスワップ成功後のみ** (rev2 B-7) —
/// 失敗した hash を書くと「更新あり」が二度と点かなくなる。
#[tauri::command]
async fn update_site_package(
    session: tauri::State<'_, SharedSession>,
    site_url: String,
    path: String,
    force: bool,
) -> Result<UpdateResult, String> {
    let Some(_guard) = UpdateGuard::acquire() else {
        return Err("別のパッケージを更新中です。完了までお待ちください".to_string());
    };
    let dir = resolve_pkg_dir(&path);
    let meta = update::read_source_meta(&dir)
        .ok_or_else(|| "このパッケージは配布サイトから取得したものではありません".to_string())?;
    let base = normalize_site_url(&site_url)?;
    if !meta_matches_site(&meta, &base) {
        return Err("取得元サイトが現在の設定と異なります".to_string());
    }

    // (a) プレイ中ガード: Windows は再生中の BGM 等がフォルダの rename を失敗させる。
    // frontend もボタンを disable するが、正本の在り処を握る backend が最終判断する。
    {
        let guard = session.lock().await;
        if let Some(s) = guard.as_ref() {
            if s.package_root == dir {
                return Err("プレイ中のパッケージは更新できません。プレイを終了してからお試しください".to_string());
            }
        }
    }

    // (b) ローカル編集: force が無ければここで止める (frontend が確認ダイアログを出す)。
    if !force {
        let current = update::tree_hash(&dir)?;
        if current != meta.tree_hash {
            return Err("このパッケージはローカルで編集されています".to_string());
        }
    }

    // --- サーバの現在値を引く (sha256 = DL 検証の expected、version は表示に使わない) ---
    let remote = fetch_package_detail(&base, &meta.id).await?;

    let parent = dir
        .parent()
        .ok_or_else(|| "パッケージの親フォルダを解決できません".to_string())?
        .to_path_buf();
    let tmp_zip = parent.join(format!(".{}.zip.part", meta.id));
    let staging = parent.join(format!(".update_tmp_{}", meta.id));

    // 一時物は成功・失敗を問わず必ず片付ける (rev2 B-7)。
    let cleanup = |zip: &Path, stage: &Path| {
        let _ = std::fs::remove_file(zip);
        let _ = std::fs::remove_dir_all(stage);
    };

    if let Err(e) = download_package_zip(&base, &meta.id, &tmp_zip).await {
        cleanup(&tmp_zip, &staging);
        return Err(e);
    }
    let content_hash = match update::sha256_file(&tmp_zip) {
        Ok(h) => h,
        Err(e) => {
            cleanup(&tmp_zip, &staging);
            return Err(format!("ダウンロードの検証に失敗: {e}"));
        }
    };
    if let Some(expected) = remote.sha256.as_deref() {
        if !expected.eq_ignore_ascii_case(&content_hash) {
            cleanup(&tmp_zip, &staging);
            return Err("ダウンロードが破損しています (ハッシュ不一致)。もう一度お試しください".to_string());
        }
    }

    // --- 展開は staging へ (rev2 A-2: tmp 自体が package root = 二重構造を作らない) ---
    let (zip2, stage2) = (tmp_zip.clone(), staging.clone());
    let extracted = tokio::task::spawn_blocking(move || {
        site::extract_package_zip_to(&zip2, &stage2)?;
        // 据える前に「パッケージとして読めるか」を確認する (壊れた配布物で旧を潰さない)。
        read_manifest(&stage2).map_err(|e| format!("パッケージとして読めません: {e}"))
    })
    .await
    .map_err(|e| format!("展開タスクの実行に失敗: {e}"));
    let _ = std::fs::remove_file(&tmp_zip); // zip はここで用済み
    let new_manifest = match extracted.and_then(|r| r) {
        Ok(m) => m,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };

    // --- スワップ (失敗時は旧フォルダへ復旧。パス・フォルダ名は不変) ---
    if let Err(e) = update::swap_in_place(&staging, &dir) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }

    // --- メタ更新はここまで来た時だけ (rev2 B-7) ---
    let to_version = (!new_manifest.version.trim().is_empty()).then(|| new_manifest.version.clone());
    let new_meta = update::SourceMeta {
        site_url: base,
        id: meta.id,
        version: to_version.clone(),
        content_hash,
        tree_hash: update::tree_hash(&dir)?,
        installed_at_unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    };
    let warning = update::write_source_meta(&dir, &new_meta).err().map(|e| {
        let w = format!("出所メタを更新できませんでした (次回の更新検知は無効): {e}");
        eprintln!("[警告] {w}");
        w
    });
    Ok(UpdateResult {
        title: new_manifest.title,
        warning,
        from_version: meta.version,
        to_version,
    })
}

/// [`open_package`] の戻り値: (package root, 開始 scenario, campaign(単発は None), 現在 module,
/// manifest, 警告)。clippy type_complexity 回避の別名 (呼び出し側のタプル分解は透過で無改修)。
type OpenedPackage = (PathBuf, Scenario, Option<Campaign>, ModuleId, PackageManifest, Vec<String>);

/// パッケージを開く共通部 (new_game / resume_game): scope 許可 + entry 分岐ロード + 注入。
/// `module` 指定で campaign のそのモジュールを開く (再開用。単発パッケージでは無視)。
fn open_package(
    app: &tauri::AppHandle,
    rel: &str,
    module: Option<&ModuleId>,
) -> Result<OpenedPackage, String> {
    let root = repo_root();
    let pkg_dir = if Path::new(rel).is_absolute() {
        PathBuf::from(rel)
    } else {
        root.join(rel)
    };
    // `..` を畳む (asset protocol は `..` 入りパスを 403 拒否。scope 許可・解決の前に必須)。
    let pkg_dir = normalize_path(&pkg_dir);

    // アセット配信: このパッケージのフォルダだけを asset protocol scope に許可する
    // (静的 allowlist でなくロード時に動的追加 = 任意パス対応かつ安全。spec 01 #2)。
    app.asset_protocol_scope()
        .allow_directory(&pkg_dir, true)
        .map_err(|e| format!("アセット scope の許可に失敗: {e}"))?;
    // 参照ストック (spec 27) も同じ経路で描く — data URL を IPC に流さないため。
    if let Some(root) = refs_root(app) {
        let _ = std::fs::create_dir_all(&root);
        let _ = app.asset_protocol_scope().allow_directory(&root, true);
    }

    // entry が campaign.yaml なら開始 (または指定) モジュールを、単発なら entry シナリオを読む。
    // どちらも package の player/globals/world を注入する (campaign は各モジュールへ継承)。
    let manifest = read_manifest(&pkg_dir).map_err(|e| e.to_string())?;
    if is_campaign_entry(&manifest.entry) {
        let loaded = load_campaign_package(&pkg_dir).map_err(|e| e.to_string())?;
        let target = module.cloned().unwrap_or_else(|| loaded.start_module.clone());
        let scenario = if target == loaded.start_module {
            loaded.scenario
        } else {
            // 再開: セーブに刻まれた途中モジュールを注入込みで開く。
            load_module_injected(&loaded.campaign, &pkg_dir, &loaded.manifest, &target)
                .map_err(|e| e.to_string())?
        };
        // campaign モジュール (scenario) の未知フィールド lint は後続 (loader が生テキストを
        // 返さない)。package.yaml 分は単発 entry と同じく載る。
        Ok((pkg_dir, scenario, Some(loaded.campaign), target, loaded.manifest, loaded.warnings))
    } else {
        let loaded = load_package(&pkg_dir).map_err(|e| e.to_string())?;
        Ok((pkg_dir, loaded.scenario, None, ModuleId::new(), loaded.manifest, loaded.warnings))
    }
}

#[tauri::command]
async fn new_game(
    app: tauri::AppHandle,
    package_path: Option<String>,
    lang: Option<String>,
    session: tauri::State<'_, SharedSession>,
) -> Result<GameView, String> {
    let rel = package_path.unwrap_or_else(|| DEFAULT_PACKAGE.to_string());
    let (pkg_dir, scenario, campaign, current_module, manifest, lint_warnings) =
        open_package(&app, &rel, None)?;
    // 伏線 (パッケージ内 memoria/) をロード。無ければ空。
    let lore = load_lore(&pkg_dir.join("memoria")).map_err(|e| e.to_string())?;

    // LLM クライアント (.env は main で読み込み済)。
    let config = LlmConfig::from_env().map_err(|e| e.to_string())?;
    // あらすじ要約用の専用 client (SUMMARY_LLM_*、spec 10)。未設定なら GM の client 共用。
    let usage_sink = app.state::<UsageState>().sink(); // spec 30: 全 client に同じ受け口
    let summarizer = LlmConfig::summary_from_env(&config)
        .map_err(|e| e.to_string())?
        .map(|c| LlmClient::new(c).map(|c| c.with_role("summary").with_usage_sink(usage_sink.clone())))
        .transpose()
        .map_err(|e| e.to_string())?;
    let mut client = LlmClient::new(config)
        .map_err(|e| e.to_string())?
        .with_role("gm")
        .with_usage_sink(usage_sink);
    // 判定様式 (spec 16): 盤面が使わない判定 op を schema から落とす (percentile → check を
    // 隠し check_under を出す / additive (既定) → 逆)。セッション開始時に一度だけ確定。
    client.set_excluded_ops(harness::excluded_check_ops(&scenario));

    let seed = resolve_seed();
    eprintln!("[seed] {seed} (再現するには LOREKEEL_SEED={seed})");
    let state = scenario.initial_state(seed);
    let title = if manifest.title.is_empty() {
        scenario.title.clone()
    } else {
        manifest.title.clone()
    };
    let view = GameView {
        title,
        location: state.location.clone(),
        description: scenario
            .location(&state.location)
            .map(|l| l.description.clone())
            .unwrap_or_default(),
        state: state_view(&state, &scenario, &[], PLAYER),
        background: background_for(&scenario, &state),
        bgm: bgm_for(&scenario, &state),
        present_characters: present_characters(&scenario, &state),
        cast: cast_view(&scenario),
        resumed: None,
        warnings: {
            let mut w = lint_warnings;
            w.extend(scenario_warnings(&scenario));
            w
        },
        synopsis: Vec::new(),
        recent_log: Vec::new(),
        map: map_view(&scenario, &state, &[]),
        decision: None, // 新規開始に決断の持ち越しは無い
        contest: None,
        facts: Vec::new(), // 新規開始に既成事実は無い (spec 20)
        facts_policy: facts_policy_str(scenario.facts_policy),
    };

    let save_path = autosave_path(&app, &pkg_dir);
    // 新セッション = 利用量の揮発分 (画像) をリセット (spec 30 Phase B。jsonl は追記のまま)。
    app.state::<UsageState>().reset_session();
    *session.lock().await = Some(GameSession {
        session_id: new_session_id(),
        state,
        scenario,
        lore,
        client,
        pending_lore: Vec::new(),
        pending_checks: Vec::new(),
        package_root: pkg_dir,
        recent_narrations: Vec::new(),
        last_display: String::new(),
        history: Vec::new(),
        campaign,
        current_module,
        campaign_memory: CampaignMemory::new(),
        manifest,
        save_path,
        package_path: rel,
        synopsis: Synopsis::default(),
        sustained_cg: None,
        epilogue: None,
        summarizer,
        facts: Vec::new(),
        participants: Vec::new(),
        host_peer: None,
        pending_inputs: std::collections::BTreeMap::new(),
        reveal: RevealView::default(),
        scene_seq: next_scene_seq(),
        last_image: None,
        // 言語設定タブ由来の lang を優先、無ければ env 既定。
        lang: match lang.as_deref() {
            Some("en") | Some("En") | Some("EN") => Lang::En,
            Some("ja") | Some("Ja") | Some("JA") => Lang::Ja,
            _ => lang_from_env(),
        },
    });
    Ok(view)
}

/// 任意のセーブファイルから、**自分のパッケージ置き場**を指して再開する
/// (spec 23 契約 resume_handoff = ホスト引き継ぎ)。SessionSave.content.path は
/// 前ホストのローカル絶対パスで他の PC では解決できない — セーブ形式は変えず、
/// 開く側が package_path を上書き指定する。パッケージの同一性は spec 17 content hash で
/// 照合し、不一致は警告のみ (authored content が違うと再開後の整合は保証できない旨)。
#[tauri::command]
async fn resume_from_file(
    app: tauri::AppHandle,
    save_file: String,
    package_path: String,
    lang: Option<String>,
    session: tauri::State<'_, SharedSession>,
) -> Result<GameView, String> {
    restore_session(&app, package_path, Path::new(&save_file), lang, session.inner()).await
}

/// パッケージの出所 content hash (spec 17 SourceMeta)。多人数 join 時の package_match
/// 照合に使う (契約: hash はパッケージ zip 全体の sha256)。手動配置 (メタ無し) は None =
/// 「照合できません」表示 (プレイは止めない — 絵が違うだけで正本はホスト)。
#[tauri::command]
fn package_content_hash(package_path: String) -> Option<String> {
    update::read_source_meta(&resolve_pkg_dir(&package_path)).map(|m| m.content_hash)
}

/// オートセーブから再開する (spec 07 Phase C)。実体は [`restore_session`]。
#[tauri::command]
async fn resume_game(
    app: tauri::AppHandle,
    package_path: String,
    lang: Option<String>,
    session: tauri::State<'_, SharedSession>,
) -> Result<GameView, String> {
    let save_path = autosave_path(&app, &resolve_pkg_dir(&package_path))
        .ok_or("アプリデータフォルダを解決できない")?;
    restore_session(&app, package_path, &save_path, lang, session.inner()).await
}

/// セーブファイルから session を復元する共通部 (オートセーブ resume / 手動スロット load)。
/// パッケージは content 参照から再ロード (骨格の単一真実源)、正本 state と語りの継続性
/// (chronicle/last_narration/pending_*/synopsis) はセーブから復元する。campaign は途中
/// モジュール + campaign_memory も復元。
///
/// **`GameSession` を丸ごと差し替える** — LLM は毎ターン messages を state/chronicle/synopsis
/// から新規構築する (持続会話は無い) ので、プレイ中にロードしても前のプレイの記憶は構造的に
/// 残らない (次ターンから GM はロードされた記憶だけを読み直す)。
/// 以後のオートセーブ書き先は常に autosave パス — ロード元スロットは上書きされない (凍結点)。
async fn restore_session(
    app: &tauri::AppHandle,
    package_path: String,
    load_from: &Path,
    lang: Option<String>,
    session: &SharedSession,
) -> Result<GameView, String> {
    // セーブを先に読む (campaign の途中モジュール指定が open_package に要る)。
    let save = load_session(load_from).map_err(|e| e.to_string())?;

    let (pkg_dir, scenario, campaign, current_module, manifest, lint_warnings) =
        open_package(app, &package_path, save.module.as_ref())?;
    let lore = load_lore(&pkg_dir.join("memoria")).map_err(|e| e.to_string())?;
    let config = LlmConfig::from_env().map_err(|e| e.to_string())?;
    let usage_sink = app.state::<UsageState>().sink(); // spec 30: 全 client に同じ受け口
    let summarizer = LlmConfig::summary_from_env(&config)
        .map_err(|e| e.to_string())?
        .map(|c| LlmClient::new(c).map(|c| c.with_role("summary").with_usage_sink(usage_sink.clone())))
        .transpose()
        .map_err(|e| e.to_string())?;
    let mut client = LlmClient::new(config)
        .map_err(|e| e.to_string())?
        .with_role("gm")
        .with_usage_sink(usage_sink);
    // 判定様式 (spec 16): new_game と同じくセッション開始時に確定。
    client.set_excluded_ops(harness::excluded_check_ops(&scenario));

    // 版不一致は警告のみ (typo 修正でセーブを全滅させない。壊れは engine の閉世界却下が守る)。
    let mut warnings = Vec::new();
    if save.package_version != manifest.version {
        warnings.push(format!(
            "パッケージの版がセーブ時 ({}) と異なります ({})。内容変更により整合しない可能性があります",
            save.package_version, manifest.version
        ));
    }

    let state = save.state;
    let title = if manifest.title.is_empty() {
        scenario.title.clone()
    } else {
        manifest.title.clone()
    };
    let view = GameView {
        title,
        location: state.location.clone(),
        description: scenario
            .location(&state.location)
            .map(|l| l.description.clone())
            .unwrap_or_default(),
        state: state_view(&state, &scenario, &save.history, PLAYER),
        background: save
            .sustained_cg
            .clone()
            .or_else(|| background_for(&scenario, &state)),
        bgm: bgm_for(&scenario, &state),
        present_characters: present_characters(&scenario, &state),
        cast: cast_view(&scenario),
        resumed: Some(ResumeView {
            turn: state.turn,
            last_narration: normalize(&save.last_narration),
            warnings,
            epilogue: save.epilogue.as_deref().map(normalize),
        }),
        warnings: {
            let mut w = lint_warnings;
            w.extend(scenario_warnings(&scenario));
            w
        },
        // あらすじ全量 + 未圧縮 tail (spec 10)。再開直後からタブが埋まる。
        synopsis: save.synopsis.entries.iter().map(synopsis_view).collect(),
        recent_log: {
            let upto = save.synopsis.compressed_upto();
            save.history.iter().filter(|l| l.turn > upto).map(log_line_view).collect()
        },
        map: map_view(&scenario, &state, &save.history),
        // 決断待ち・対決はセーブを跨いで生きる (spec 18) — 再開直後にパネルを復元する。
        decision: decision_view(&state, &scenario),
        contest: contest_view(&state, &scenario),
        // 既成事実 (spec 20) — セーブから復元してタブを埋める。
        facts: fact_views(&save.facts),
        facts_policy: facts_policy_str(scenario.facts_policy),
    };

    // オートセーブの書き先 (ロード元がスロットでも常に autosave パス = スロットは凍結点のまま)。
    let autosave = autosave_path(app, &pkg_dir);
    // 新セッション = 利用量の揮発分 (画像) をリセット (spec 30 Phase B。jsonl は追記のまま)。
    app.state::<UsageState>().reset_session();
    *session.lock().await = Some(GameSession {
        session_id: new_session_id(),
        state,
        scenario,
        lore,
        client,
        pending_lore: save.pending_lore,
        pending_checks: save.pending_checks,
        package_root: pkg_dir,
        last_display: save.last_narration.clone(),
        recent_narrations: harness::seed_recent_narrations(save.recent_narrations, &save.last_narration),
        history: save.history,
        campaign,
        current_module,
        campaign_memory: save.campaign_memory,
        manifest,
        save_path: autosave,
        package_path,
        synopsis: save.synopsis,
        summarizer,
        facts: save.facts,
        sustained_cg: save.sustained_cg,
        epilogue: save.epilogue.clone(),
        // 卓は揮発 (契約 participants) — セーブから復元しない。再開時はホストが張り直す。
        // 開帳の保留もロードで破棄 (spec 18: リロード = 自動開帳は許容)。
        participants: Vec::new(),
        host_peer: None,
        pending_inputs: std::collections::BTreeMap::new(),
        reveal: RevealView::default(),
        scene_seq: next_scene_seq(),
        last_image: None,
        lang: match lang.as_deref() {
            Some("en") | Some("En") | Some("EN") => Lang::En,
            Some("ja") | Some("Ja") | Some("JA") => Lang::Ja,
            _ => lang_from_env(),
        },
    });
    Ok(view)
}

/// 現在の session を SessionSave (正本 + 語りの継続性) へスナップショットする。
/// オートセーブ (play_turn) と手動スロット (save_slot) の共通部 — 同じ器を書く。
fn session_save_of(sess: &GameSession) -> SessionSave {
    SessionSave {
        version: SAVE_VERSION,
        content: SavedContent::Package { path: sess.package_path.clone() },
        package_version: sess.manifest.version.clone(),
        module: sess.campaign.is_some().then(|| sess.current_module.clone()),
        state: sess.state.clone(),
        campaign_memory: sess.campaign_memory.clone(),
        history: sess.history.clone(),
        last_narration: sess.last_narration().to_string(),
        recent_narrations: sess.recent_narrations.clone(),
        pending_checks: sess.pending_checks.clone(),
        pending_lore: sess.pending_lore.clone(),
        facts: sess.facts.clone(),
        synopsis: sess.synopsis.clone(),
        sustained_cg: sess.sustained_cg.clone(),
        epilogue: sess.epilogue.clone(),
    }
}

// =============================================================================
// 既成事実 (spec 20) — ユーザー専権の編集 (追加・編集・削除)。成功後は即時 autosave
// (眺めるだけで消える事故を防ぐ)。GM 提案の採否は play_turn 側 (apply_gm_facts)。
// =============================================================================

/// 既成事実編集コマンドの戻り: 更新後の全量 (スコア降順) + 満杯 add で押し出された行 (トースト用)。
#[derive(Serialize)]
struct FactsOpView {
    facts: Vec<FactView>,
    evicted: Option<String>,
}

/// 受理ターン・決断・対決ラウンド・既成事実編集の後の autosave (5 経路の唯一の実体)。
/// 失敗しても進行は止めない (セーブは救済機構でセッション本体を殺さない) が、**黙らない** —
/// eprintln はリリースビルドで見えないので `autosave-failed` イベントでトーストへ
/// (failures #98 の棚卸し、2026-09-06)。黙ると「進めたつもりの進行が次回起動で消える」=
/// spec 07 が守るはずのものを静かに失う形になる。失敗は受理ターンごとに高々 1 回鳴るので、
/// トーストの再表示が「まだ失敗している」の合図を兼ねる (`synopsis-failed` と同じ流儀)。
fn autosave(app: &tauri::AppHandle, sess: &GameSession) {
    use tauri::Emitter;
    let Some(path) = sess.save_path.as_ref() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = save_session(path, &session_save_of(sess)) {
        let msg = e.to_string();
        eprintln!("[警告] オートセーブ失敗: {msg}");
        let _ = app.emit("autosave-failed", msg);
    }
}

#[tauri::command]
async fn facts_add(
    app: tauri::AppHandle,
    text: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<FactsOpView, String> {
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが開始されていません")?;
    // 権限は UI で隠すだけでなくここでも通さない (二層防衛 — #50 の教訓)。
    if !sess.scenario.facts_policy.allows_write() {
        return Err("このシナリオでは既成事実の追記は作者が制限しています".into());
    }
    let (added, evicted) = harness::apply_user_add(&mut sess.facts, &text, sess.state.turn);
    if added.is_none() {
        return Err("既成事実が空です".into());
    }
    autosave(&app, sess);
    Ok(FactsOpView { facts: fact_views(&sess.facts), evicted: evicted.map(|m| m.text) })
}

#[tauri::command]
async fn facts_edit(
    app: tauri::AppHandle,
    id: u64,
    text: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<FactsOpView, String> {
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが開始されていません")?;
    if !sess.scenario.facts_policy.allows_write() {
        return Err("このシナリオでは既成事実の編集は作者が制限しています".into());
    }
    if harness::apply_user_edit(&mut sess.facts, id, &text).is_none() {
        return Err("既成事実を編集できません (空または対象が見つからない)".into());
    }
    autosave(&app, sess);
    Ok(FactsOpView { facts: fact_views(&sess.facts), evicted: None })
}

#[tauri::command]
async fn facts_delete(
    app: tauri::AppHandle,
    id: u64,
    session: tauri::State<'_, SharedSession>,
) -> Result<FactsOpView, String> {
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが開始されていません")?;
    if !sess.scenario.facts_policy.allows_delete() {
        return Err("このシナリオでは既成事実の削除は作者が制限しています".into());
    }
    if !harness::apply_user_delete(&mut sess.facts, id) {
        return Err("対象の既成事実が見つかりません".into());
    }
    autosave(&app, sess);
    Ok(FactsOpView { facts: fact_views(&sess.facts), evicted: None })
}

// =============================================================================
// 手動セーブスロット (spec 07 Phase D) — 「気に入ったシーンから何度でもやり直す」
// =============================================================================

/// アセット ID → 絶対パス解決 (spec 23 Phase A)。DTO は ID を運び、各クライアントが
/// **自分の**ローカルパッケージで解決する (transport seam の外 — ホストへ問い合わせない。
/// ゲストは自分のコピーで解決する Multiplayer 契約 asset_wire の実装)。
/// 検証 (トラバーサル遮断・実在確認) は harness::resolve_asset がそのまま担う。
/// 不在/不正 ID は None = frontend は表示スキップ (プレイ継続)。
#[tauri::command]
async fn resolve_asset_path(
    kind: String,
    id: String,
    session: tauri::State<'_, SharedSession>,
    guest_root: tauri::State<'_, GuestAssetRoot>,
) -> Result<Option<String>, String> {
    let k = match kind.as_str() {
        "images" => AssetKind::Images,
        "audios" => AssetKind::Audios,
        _ => return Err(format!("未知のアセット種別: {kind}")),
    };
    let guard = session.lock().await;
    // 正本 session が無ければゲスト root (spec 23 — ゲストの backend は遊休で session を
    // 持たないが、アセットは自分のローカルコピーで解決する = 契約 asset_wire)。
    let root = match guard.as_ref() {
        Some(sess) => sess.package_root.clone(),
        None => guest_root
            .lock()
            .await
            .clone()
            .ok_or("ゲームが開始されていません (ゲストは先に join_as_guest)")?,
    };
    Ok(resolve_asset(&root, k, &id).map(|p| p.to_string_lossy().into_owned()))
}

/// ゲスト参加の開始 (spec 23 Phase C)。正本 (GameSession) はホストにしか無いが、
/// アセットは自分のローカルパッケージで解決する — その root 登録と asset protocol の
/// 動的 scope 許可 (new_game と同じ流儀) だけを行う。
#[tauri::command]
async fn begin_guest_session(
    app: tauri::AppHandle,
    package_path: String,
    guest_root: tauri::State<'_, GuestAssetRoot>,
) -> Result<(), String> {
    let dir = normalize_path(&resolve_pkg_dir(&package_path));
    if !dir.join("package.yaml").is_file() {
        return Err(format!("パッケージが見つかりません: {}", dir.display()));
    }
    app.asset_protocol_scope()
        .allow_directory(&dir, true)
        .map_err(|e| e.to_string())?;
    *guest_root.lock().await = Some(dir);
    Ok(())
}

// =============================================================================
// 卓の一時パッケージ中継 (spec 23 契約 package_relay / outcast Spec 30)
// =============================================================================
//
// 正はホストの実ファイル。卓を開く = ホストが zip を預ける / join = ゲストが落とす /
// 卓の開始 = ホストが捨てる。認可は room_code そのもの (bearer capability) で、
// 追加の認証は作らない。書庫 (spec 05) とは別経路 — 一覧に出ず恒久保存もしない。
// 純関数部 (zip 化・形式検査) は [`relay`]、ここは HTTP と置き場の解決だけ。

/// 中継 PUT の応答 (outcast Spec 30 が Kataribe 側へ戻した確定値)。
#[derive(Serialize, Deserialize)]
struct RelayUpload {
    /// 預けたバイト列の sha256 (クォート**なし**の生 hex)。キャッシュ鍵になる。
    sha256: String,
    size: i64,
    /// RFC3339 の **目安**。実削除は sweep 実行時なので最大 30 分遅れる (早くは消えない)。
    #[serde(default)]
    expires_at: String,
}

/// サーバのエラー応答から人が読める一文を作る (本文があればそれを優先)。
async fn relay_error(action: &str, res: reqwest::Response) -> String {
    let status = res.status();
    let body = res.text().await.unwrap_or_default();
    let detail = body.trim();
    let hint = match status.as_u16() {
        400 => "パッケージの内容が受け付けられませんでした",
        413 => "パッケージが大きすぎます (上限 100MB)",
        429 => "アップロードが続きすぎました。少し待ってからもう一度お試しください",
        503 => "サーバの空き容量が不足しています",
        _ => "サーバがエラーを返しました",
    };
    if detail.is_empty() {
        format!("{action}に失敗しました: {hint} ({status})")
    } else {
        format!("{action}に失敗しました: {hint} ({status}) {detail}")
    }
}

/// **ホスト**: パッケージを zip に固めて中継へ預ける (卓を開いた直後)。
///
/// 失敗しても卓は成立する (呼び出し側は手動選択へ fallback する) ので、ここでは
/// 素直にエラーを返す。zip はメモリに載せてから送る — 上限 100MB で、実際の
/// パッケージは数 MB 級 (アセット作法が WebP/Ogg 推奨なのはこの経済にも効く)。
#[tauri::command]
async fn relay_upload_package(
    app: tauri::AppHandle,
    site_url: String,
    room_code: String,
    package_path: String,
) -> Result<RelayUpload, String> {
    let base = normalize_site_url(&site_url)?;
    let url = relay::relay_url(&base, &room_code)?;
    let dir = normalize_path(&resolve_pkg_dir(&package_path));
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("アプリデータ置き場を解決できません: {e}"))?;
    let dl_dir = data_dir.join("downloads");
    std::fs::create_dir_all(&dl_dir).map_err(|e| format!("一時置き場を作成できません: {e}"))?;
    // room_code は英数 22 桁を検証済み = ファイル名に直接使える。
    let tmp = dl_dir.join(format!("table_{room_code}.zip.part"));

    // zip 化 + 読み出し + 一時ファイルの後始末は同期 IO/CPU なので blocking プールへ。
    let tmp2 = tmp.clone();
    let bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        relay::zip_package_folder(&dir, &tmp2)?;
        let body = std::fs::read(&tmp2).map_err(|e| format!("一時 zip を読めません: {e}"));
        let _ = std::fs::remove_file(&tmp2);
        body
    })
    .await
    .map_err(|e| format!("zip 化タスクの実行に失敗: {e}"))??;

    let size = bytes.len() as i64;
    let res = site_client()?
        .put(&url)
        .header("content-type", "application/zip")
        .body(bytes)
        .send()
        .await
        .map_err(|e| format!("中継サーバに接続できません: {e}"))?;
    if !res.status().is_success() {
        return Err(relay_error("パッケージの配布", res).await);
    }
    // 応答が読めなくても預かりは成功している → 自前計算に落とさず素直に失敗を返す
    // (sha256 が無いとゲストのキャッシュ鍵が立たないので、ここは黙って進めない)。
    let mut up: RelayUpload = res
        .json()
        .await
        .map_err(|e| format!("中継サーバの応答が読めません: {e}"))?;
    if !relay::valid_sha256(&up.sha256) {
        return Err("中継サーバの応答が不正です (sha256 の形式)".to_string());
    }
    if up.size == 0 {
        up.size = size;
    }
    Ok(up)
}

/// **ゲスト**: 中継からパッケージを受け取る (join 時)。
///
/// `expected_sha256` はホストが hello で申告した値。**キャッシュ命中なら再 DL しない**
/// (同一版の再 join・翌週の同卓)。展開先は `app_data_dir/packages/table/{sha256}` で、
/// 書庫の取得物 (`packages/<フォルダ名>`) とは置き場ごと分ける — 卓限りの一時物を
/// パッケージ一覧に混ぜない。zip 検証はサーバを信用しない二層 (`site::extract_*` と同一)。
#[tauri::command]
async fn relay_fetch_package(
    app: tauri::AppHandle,
    site_url: String,
    room_code: String,
    expected_sha256: Option<String>,
) -> Result<InstalledPackage, String> {
    let base = normalize_site_url(&site_url)?;
    let url = relay::relay_url(&base, &room_code)?;
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("アプリデータ置き場を解決できません: {e}"))?;
    let table_dir = data_dir.join("packages").join("table");
    let dl_dir = data_dir.join("downloads");
    std::fs::create_dir_all(&table_dir).map_err(|e| format!("展開先を作成できません: {e}"))?;
    std::fs::create_dir_all(&dl_dir).map_err(|e| format!("一時置き場を作成できません: {e}"))?;

    // 遠隔由来の値をパス成分にするので形式を検査してから使う (`..` を差し込ませない)。
    let expected = match expected_sha256.as_deref().map(str::trim) {
        Some(h) if !h.is_empty() => {
            if !relay::valid_sha256(h) {
                return Err("ホストが申告したハッシュの形式が不正です".to_string());
            }
            Some(h.to_string())
        }
        _ => None,
    };

    // --- キャッシュ命中 (再 DL しない) ---
    if let Some(h) = &expected {
        let cached = table_dir.join(h);
        if cached.join("package.yaml").is_file() {
            if let Ok(m) = read_manifest(&cached) {
                return Ok(InstalledPackage {
                    path: cached.to_string_lossy().into_owned(),
                    title: m.title,
                    warning: None, // 卓の一時キャッシュは出所メタを持たない (更新検知の対象外)
                });
            }
        }
    }

    // --- DL (ストリームで一時ファイルへ。上限超過で即中断) ---
    let tmp = dl_dir.join(format!("table_{room_code}.zip.part"));
    let mut res = site_client()?
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("中継サーバに接続できません: {e}"))?;
    if res.status() == reqwest::StatusCode::NOT_FOUND {
        return Err("ホストのパッケージが中継に見つかりません (卓が既に始まっているか、期限切れです)".to_string());
    }
    if !res.status().is_success() {
        return Err(relay_error("パッケージの受け取り", res).await);
    }
    // ETag は保存時に計算済みの sha256 (ダブルクォート込み)。剥がして比較材料にする。
    let etag = res
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim_matches('"').to_ascii_lowercase());

    let mut out =
        std::fs::File::create(&tmp).map_err(|e| format!("一時ファイルを作成できません: {e}"))?;
    let mut written: u64 = 0;
    loop {
        let chunk = match res.chunk().await {
            Ok(Some(c)) => c,
            Ok(None) => break,
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(format!("受信中に切断されました: {e}"));
            }
        };
        written += chunk.len() as u64;
        if written > MAX_DOWNLOAD_BYTES {
            let _ = std::fs::remove_file(&tmp);
            return Err("ファイルが大きすぎます (110MB 超)".to_string());
        }
        if let Err(e) = std::io::Write::write_all(&mut out, &chunk) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("一時ファイルへの書き込みに失敗: {e}"));
        }
    }
    drop(out);

    // --- 指紋の照合 (ホスト申告 > ETag の順。どちらも無ければ自前計算をそのまま採る) ---
    let actual = match update::sha256_file(&tmp) {
        Ok(h) => h,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("受信データの検証に失敗: {e}"));
        }
    };
    let reference = expected.clone().or(etag);
    if let Some(r) = &reference {
        if !r.eq_ignore_ascii_case(&actual) {
            let _ = std::fs::remove_file(&tmp);
            return Err("受け取ったパッケージがホストのものと一致しません (再取得してください)".to_string());
        }
    }

    // --- 検証 + 展開 (hash キーの置き場へ。同一版が既にあれば展開し直さない) ---
    let dest = table_dir.join(&actual);
    if !dest.join("package.yaml").is_file() {
        let tmp2 = tmp.clone();
        let dest2 = dest.clone();
        let extracted =
            tokio::task::spawn_blocking(move || site::extract_package_zip_to(&tmp2, &dest2))
                .await
                .map_err(|e| format!("展開タスクの実行に失敗: {e}"));
        let _ = std::fs::remove_file(&tmp);
        extracted??;
    } else {
        let _ = std::fs::remove_file(&tmp);
    }

    match read_manifest(&dest) {
        Ok(m) => Ok(InstalledPackage {
            path: dest.to_string_lossy().into_owned(),
            title: m.title,
            warning: None, // 同上
        }),
        Err(e) => {
            // 読めない配布物は据え置かない (次の join で壊れたキャッシュに当たらない)。
            let _ = std::fs::remove_dir_all(&dest);
            Err(format!("パッケージとして読めません: {e}"))
        }
    }
}

/// **ホスト**: 中継の一時ファイルを捨てる (卓の開始時・卓を閉じたとき)。
///
/// 冪等 (不在でも成功)。呼び出し側は失敗を握り潰してよい — 取りこぼしはサーバ側の
/// TTL sweep が回収する (削除の二層)。
#[tauri::command]
async fn relay_delete_package(site_url: String, room_code: String) -> Result<(), String> {
    let base = normalize_site_url(&site_url)?;
    let url = relay::relay_url(&base, &room_code)?;
    let res = site_client()?
        .delete(&url)
        .send()
        .await
        .map_err(|e| format!("中継サーバに接続できません: {e}"))?;
    if res.status().is_success() {
        Ok(())
    } else {
        Err(relay_error("パッケージの取り下げ", res).await)
    }
}

/// **ダイスの seed を振り直す** (プレイヤーの meta 操作)。
///
/// 決定論の裏返しで、セーブ地点からやり直しても出目が同じになり別の筋を見られない。
/// その逃げ道で、save/load と同じ層にある — LLM の op にも authored トリガーにも経路が無い。
///
/// **ここでは保存しない**。次に保存される時 (受理ターンの autosave / 手動スロット) に
/// 新しい seed が書かれる。押しただけで既存のセーブを塗り替えないための線引き
/// (押した直後にやめれば、セーブは元の seed のまま残る)。
#[tauri::command]
async fn reset_seed(session: tauri::State<'_, SharedSession>) -> Result<u64, String> {
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが開始されていません")?;
    // OS 時刻のナノ秒を種にする (gm_core は純粋なので乱数源を持たない = 上位の責務)。
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        // 同一ナノ秒で二度押しても同じ種にならないよう、現在の seed を混ぜる。
        ^ sess.state.rng.seed.rotate_left(17);
    sess.state.reseed(seed);
    Ok(seed)
}

/// 手動セーブスロットの一覧 (5 本、空きも含む)。
/// `package_path` 省略時は**プレイ中 session のパッケージ** (セーブモード = 保存先の真実は
/// session が握る — ヘッダーの選択を後から変えても保存先はプレイ中のゲーム)。
/// 指定時はそのパッケージ (ロードモード = ヘッダーで選択中のパッケージ、「続きから」と同じ意味論)。
#[tauri::command]
async fn list_save_slots(
    app: tauri::AppHandle,
    package_path: Option<String>,
    session: tauri::State<'_, SharedSession>,
) -> Result<Vec<SlotView>, String> {
    let pkg_dir = match package_path {
        Some(p) => resolve_pkg_dir(&p),
        None => session
            .lock()
            .await
            .as_ref()
            .map(|s| s.package_root.clone())
            .ok_or("ゲームが開始されていません")?,
    };
    Ok((1..=SAVE_SLOTS).map(|n| slot_view(&app, &pkg_dir, n)).collect())
}

/// 現在のプレイ状態を手動スロットへ保存する。autosave と同じ器 (SessionSave) をスロット名で
/// 書くだけ — autosave が「最新進捗」、スロットは「気に入ったシーンの凍結点」(ロードしても
/// 上書きされないので、同じ場面を何度でもロールプレイし直せる)。
#[tauri::command]
async fn save_slot(
    app: tauri::AppHandle,
    slot: u8,
    session: tauri::State<'_, SharedSession>,
) -> Result<SlotView, String> {
    if !(1..=SAVE_SLOTS).contains(&slot) {
        return Err(format!("スロットは 1〜{SAVE_SLOTS} です"));
    }
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let path = slot_save_path(&app, &sess.package_root, slot)
        .ok_or("アプリデータフォルダを解決できない")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("セーブフォルダの作成に失敗: {e}"))?;
    }
    let save = session_save_of(sess);
    let pkg_root = sess.package_root.clone();
    drop(guard);
    save_session(&path, &save).map_err(|e| e.to_string())?;
    Ok(slot_view(&app, &pkg_root, slot))
}

/// 手動スロットから再開する。実体は [`restore_session`] (resume_game と同経路) —
/// `GameSession` を丸ごと差し替えるので、プレイ中でも前のプレイは忘れられ、GM は次ターンから
/// ロードされた state/chronicle/あらすじだけを読み直す (LLM に持続会話は無い)。
/// ロード時に autosave は書かない (「眺めるだけロード」が最新進捗を壊さない —
/// autosave が動くのはロード後の最初の受理ターンから)。
#[tauri::command]
async fn load_slot(
    app: tauri::AppHandle,
    package_path: String,
    slot: u8,
    lang: Option<String>,
    session: tauri::State<'_, SharedSession>,
) -> Result<GameView, String> {
    if !(1..=SAVE_SLOTS).contains(&slot) {
        return Err(format!("スロットは 1〜{SAVE_SLOTS} です"));
    }
    let path = slot_save_path(&app, &resolve_pkg_dir(&package_path), slot)
        .ok_or("アプリデータフォルダを解決できない")?;
    restore_session(&app, package_path, &path, lang, session.inner()).await
}

/// あらすじ圧縮ジョブを実行する (spec 10)。成功 = complete / 失敗 = abandon (非致命 —
/// あふれ契機は次ターン再計算、遷移契機は範囲凍結で同一リトライ)。
/// 要約は SUMMARY_LLM_* の専用 client、無ければ GM の client を共用する。
/// 失敗は `synopsis-failed` イベントで frontend にも通知する (リリースビルドは
/// コンソールが無く eprintln だけでは一般ユーザーが気づけない — 恒久失敗 =
/// 規約違反等で永遠にあらすじが作られない事態を可視化する)。
async fn run_synopsis_job(app: &tauri::AppHandle, sess: &mut GameSession, job: &SynopsisJob) {
    use tauri::Emitter;
    let req = sess.synopsis.build_request(&sess.history, job);
    let result = match &sess.summarizer {
        Some(s) => s.summarize(&req).await,
        None => sess.client.summarize(&req).await,
    };
    match result {
        Ok(text) => sess.synopsis.complete(job, &text),
        Err(e) => {
            // K 回続けて失敗した範囲は機械 join で確定して先へ進む (詰まりの回避 > 質)。
            let joined = sess.synopsis.abandon(job, &sess.history);
            let msg = if joined {
                format!("{e} — 同じ範囲で続けて失敗したので、機械的な要約で先へ進めました")
            } else {
                e.to_string()
            };
            eprintln!("[警告] あらすじ要約に失敗 (プレイは続行し後で再試行): {msg}");
            let _ = app.emit("synopsis-failed", msg);
        }
    }
}

/// エピローグを書く (spec 11)。GM と同じ設定 (モデル・鍵・思考の深さ・出力上限) の**別の client**
/// で書く — 挿絵のプロンプト書きと同じ形 (2026-12-01)。
///
/// 旧形は GM の client をそのまま使っていたので、(1) 利用量ログ (`usage.jsonl`) ではターン本体と
/// 同じ `gm` に記録され、結末を何度も見直した夜の「毎ターン後の 6〜8k」が何なのかをログから
/// 見分けられなかった (あらすじだと疑って半日かけた)、(2) GM の client の `CacheStat` に
/// エピローグの 1 回が混ざり、キャッシュの警告の連続 miss に数えられ、コンテキストの使用率が
/// エピローグの入力で上書きされていた。役割は `epilogue`。
async fn write_epilogue(
    gm: &LlmClient,
    sink: Option<UsageSink>,
    req: &harness::EpilogueRequest,
) -> Result<String, String> {
    let mut writer = LlmClient::new(gm.config().clone())
        .map_err(|e| e.to_string())?
        .with_role("epilogue");
    if let Some(sink) = sink {
        writer = writer.with_usage_sink(sink);
    }
    harness::generate_epilogue(&writer, req).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn play_turn(
    app: tauri::AppHandle,
    action: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<TurnView, String> {
    let mut guard = session.lock().await;
    let sess = guard
        .as_mut()
        .ok_or("ゲームが開始されていません (先に new_game を呼んでください)")?;
    // 単騎 (従来経路)。party 空 = prompt は多人数機構の導入前と 1 バイトも変わらない。
    do_play_turn(&app, sess, action, &[]).await
}

/// 多人数: 入力窓を締めて全員分を束ね、**1 回のターン**として回す (spec 23 決定 4 =
/// 3 人が個別にターンを回すと 3 倍のフルプロンプト再課金、束ねれば 1 往復のまま)。
///
/// 締切の判断 (全員提出 / タイマー満了 / ホスト強制) は**ホスト frontend の責務** —
/// backend は「いま締める」と言われた時点の提出物で合成する (タイマーはホスト時刻基準、
/// 契約 input_window)。未提出者は「（黙って様子を見ている）」で必ず prompt に載る。
#[tauri::command]
async fn play_party_turn(
    app: tauri::AppHandle,
    session: tauri::State<'_, SharedSession>,
) -> Result<TurnView, String> {
    let mut guard = session.lock().await;
    let sess = guard
        .as_mut()
        .ok_or("ゲームが開始されていません (先に new_game を呼んでください)")?;
    if sess.participants.len() < 2 {
        return Err("多人数の卓が開かれていません (先に set_participants で参加者を宣言してください)".into());
    }
    if sess.pending_inputs.is_empty() {
        return Err("誰も行動を提出していません (全員未提出のまま締め切ることはできません)".into());
    }
    let inputs: Vec<harness::PartyInput> = sess
        .participants
        .iter()
        .map(|p| harness::PartyInput {
            member: harness::PartyMember {
                entity: p.entity_id.clone(),
                name: p.display_name.clone(),
            },
            action: sess.pending_inputs.get(&p.peer_id).cloned(),
        })
        .collect();
    let action = harness::compose_party_action(&inputs);
    let party = sess.party_members();
    let view = do_play_turn(&app, sess, action, &party).await?;
    // 受理で入力窓を空にする。却下は state 無傷 — 提出物を残し、書き直すか
    // そのまま締め直すかをホストが選べる (窓の中身を勝手に捨てない)。
    if view.accepted {
        sess.pending_inputs.clear();
    }
    Ok(view)
}

/// プレイスルーの識別子 = 開始時刻の unix ミリ秒。
///
/// **`turn` は新規ゲームでリセットされる**ので、これが無いと consistency.jsonl を後から
/// 読むときに別セッションの行が混ざる (2026-09-21 の実データで 43 行が 4 セッション混在)。
fn new_session_id() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis().to_string())
        .unwrap_or_else(|_| "0".to_string())
}

/// 一貫性検査の記録先 (`app_data/logs/consistency.jsonl` 固定)。
///
/// **会話ログの保存先設定には従わせない** — 会話ログはユーザーが読む物、こちらは機械が読む物
/// (spec 30 の `usage.jsonl` と同じ線引き)。
fn consistency_log_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    default_log_dir(app).map(|d| d.join("consistency.jsonl"))
}

/// 検査 1 回を jsonl へ 1 行追記する。**失敗は呼び出し側が握り潰す** (計器の失敗で
/// プレイを止めない)。
fn append_consistency_line(
    path: &Path,
    session_id: &str,
    turn: u64,
    action: &str,
    report: &harness::ConsistencyReport,
) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let t_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    // **語り本文は書かない** — 機械が読む計器であり、本文は会話ログ側にある。
    let row = serde_json::json!({
        "t_ms": t_ms,
        // **`turn` の前に置く** — 読むときはまずセッションで束ねる (turn は新規ゲームで戻る)。
        "session": session_id,
        "turn": turn,
        "action": action,
        "model": report.model,
        "prompt_tokens": report.prompt_tokens,
        "completion_tokens": report.completion_tokens,
        "findings": report.findings.iter().map(|f| serde_json::json!({
            "question_id": f.question_id,
            "score": f.score,
            "flagged": f.flagged,
        })).collect::<Vec<_>>(),
    });
    let mut line = serde_json::to_string(&row).map_err(std::io::Error::other)?;
    line.push('\n');
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    f.write_all(line.as_bytes())
}

/// 受理ターンの語りを検査する (spec 32 Phase A)。
///
/// **開発者モードかつ Jev の鍵が在るときだけ**動く。それ以外では Jev クライアントすら作らない
/// = 機構ごと存在しない (opt-in)。
///
/// **失敗は握り潰す。** 検査は観測であってターンの正しさの条件ではない — Gemini 明示キャッシュで
/// 確立した「最適化と正しさの分離」と同じ規律で、ここが落ちてもターンは通す。
async fn run_consistency_check(
    app: &tauri::AppHandle,
    session_id: &str,
    snapshot: harness::ConsistencySnapshot,
    narration: &str,
    moved_by_op: bool,
    turn: u64,
    action: &str,
) -> Option<ConsistencyView> {
    use harness::ConsistencyChecker;

    let client = llm_client::jev::JevClient::from_env()?;
    let query = harness::ConsistencyQuery {
        snapshot,
        narration: narration.to_string(),
        moved_by_op,
    };
    let report = match client.check(&query).await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[consistency] 検査に失敗 (ターンは続行): {e}");
            return None;
        }
    };
    if let Some(path) = consistency_log_path(app) {
        if let Err(e) = append_consistency_line(&path, session_id, turn, action, &report) {
            eprintln!("[consistency] jsonl の追記に失敗: {e}");
        }
    }
    let mut findings: Vec<&harness::Finding> = report.findings.iter().collect();
    findings.sort_by(|a, b| b.score.total_cmp(&a.score));
    Some(ConsistencyView {
        findings: findings
            .into_iter()
            .map(|f| ConsistencyFindingView {
                axis: f.axis.label().to_string(),
                question_id: f.question_id.clone(),
                score: f.score,
                flagged: f.flagged,
                advisory: f.axis.is_advisory(),
            })
            .collect(),
        model: report.model,
    })
}

/// 1 ターンの共通実体 (単騎 play_turn / 多人数 play_party_turn の合流点)。
/// `action` は単騎なら生の行動文、多人数なら発話者名つきの合成文。
async fn do_play_turn(
    app: &tauri::AppHandle,
    sess: &mut GameSession,
    action: String,
    party: &[harness::PartyMember],
) -> Result<TurnView, String> {
    use tauri::Emitter;

    // spec 18 Phase B: 決断待ちの間はターンを回さない (frontend の入力ロックと二層)。
    // 凍結された帰結が未確定のまま GM に語らせると、確定前の世界を既成事実化してしまう。
    if !sess.state.pending_decisions.is_empty() {
        return Err("ダイスの決断が残っています。先に受け入れる/押す/払うを選んでください".into());
    }
    // spec 18 Phase C: 対決の進行中もターンを回さない (決着が先。engine 側の
    // ContestInProgress 却下と二層)。
    if sess.state.pending_contest.is_some() {
        return Err("対決が進行中です。決着がつくまで次の行動はできません".into());
    }

    // spec 10: このターンで増えた分の差分計上用スナップショット (あらすじ / chronicle)。
    let syn_before = sess.synopsis.entries.len();
    let hist_before = sess.history.len();
    // spec 32 Phase A: 語りの検査は**ターン開始時**の盤面で行う。移動ターンの語りは
    // 出発地で始まるので、適用後の presence で判定すると不在発話として誤検出される
    // (実測: 移動後 0.94 / 出発地 0.13)。dev mode でなければ作らない = コストゼロ。
    let consistency_before = harness::prompt::dev_mode_enabled().then(|| {
        (
            sess.state.location.clone(),
            harness::consistency_snapshot(&sess.state, &sess.scenario, &sess.recent_narrations),
        )
    });

    // 前ターンの伏線・判定結果・語りは借用で渡す。入れ替えるのは受理されたときだけ (下の
    // Accepted の腕)。2026-11-24 までは伏線と判定結果を run_turn の前に取り出して空にして
    // いたため、その 1 ターンが却下か LLM の失敗で終わると二度と GM に届かなかった。
    let outcome = run_turn(
        &sess.client,
        &mut sess.state,
        &sess.scenario,
        action.trim(),
        MAX_ATTEMPTS,
        sess.lang,
        &sess.pending_lore,
        &sess.pending_checks,
        // 借用のまま渡す (2026-09-13 まで `mem::take` していたため、却下ターンの次は継続文脈が空だった)。
        &sess.recent_narrations,
        &sess.history,
        &sess.synopsis.entries,
        &sess.facts,
        party,
    )
    .await
    .map_err(|e| e.to_string())?;

    let mut view = match outcome {
        TurnOutcome::Accepted {
            narration,
            gm_narration,
            segments,
            summary,
            rolls,
            checks,
            stat_rolls,
            fired,
            attempts,
            retries,
            tags,
        } => {
            // spec 20: 既成事実はユーザーが宣言する欄になった (GM は読むだけ) ので、
            // ターン処理では触らない — 変化はコマンド (facts_add/edit/delete) 側で起きる。
            // 発火ビートの cue を Memoria で解決 (memoria_bridge)。
            let resolved = resolve_recall(&sess.lore, &fired);
            // 持続 CG (2026-07-28): show で立ち、hide で消える。次ターン以降の背景になる。
            sess.sustained_cg = resolve_sustained_cg(sess.sustained_cg.clone(), &resolved);
            // ビートは GM が見ていない筋書きの出来事 — 継続文脈と経緯ログの両方へ併記する。
            let beat_texts: Vec<String> = resolved.iter().map(|b| b.narration.clone()).collect();
            // 次ターンの継続文脈に持ち越す (既出情景の繰り返し防止。ビート込み)。
            // spec 35: GM への還流は id つきの書式 (段の形で思い出させる)、表示用は別に持つ。
            harness::push_recent_narration(
                &mut sess.recent_narrations,
                carryover_narration(&gm_narration, &beat_texts, &checks),
                harness::recent_turns_limit(),
            );
            sess.last_display = carryover_narration(&narration, &beat_texts, &checks);
            // 経緯ログに積む (GM の summary、無ければ narration 冒頭へ fallback。
            // tags/checks は engine 事実の機械タグ = retrieval の接地、spec 08-B)。
            sess.history.push(chronicle_entry(
                sess.state.turn,
                action.trim(),
                &summary,
                &narration,
                &beat_texts,
                &tags,
                &checks,
            ));
            let beats = resolved
                .iter()
                .map(|b| BeatView {
                    narration: normalize(&b.narration),
                    recalled: b.recalled.iter().map(|f| normalize(&f.text)).collect(),
                    // イベント CG / 発火 SE はアセット ID をそのまま運ぶ (spec 23 Phase A)。
                    image: b.image.clone(),
                    image_mode: b.image_mode.map(|m| match m {
                        ImageMode::Background => "background".to_string(),
                        ImageMode::Overlay => "overlay".to_string(),
                    }),
                    image_hold: b.image_hold.map(|h| match h {
                        ImageHold::Show => "show".to_string(),
                        ImageHold::Hide => "hide".to_string(),
                    }),
                    sound: b.sound.clone(),
                })
                .collect();
            // 次ターンの語りに織り込ませる伏線を持ち越す。
            sess.pending_lore = resolved.into_iter().flat_map(|b| b.recalled).collect();

            let check_views: Vec<CheckView> = checks
                .iter()
                .map(|c| CheckView {
                    entity: c.entity.clone(),
                    stat: c.stat.clone(),
                    sides: c.sides,
                    count: c.count,
                    times: c.times,
                    roll: c.roll,
                    modifier: c.modifier,
                    total: c.total,
                    dc: c.dc,
                    success: c.success,
                    narration: normalize(&c.narration),
                    // 結末効果音はアセット ID をそのまま運ぶ (spec 23 Phase A)。
                    sound: (!c.sound.is_empty()).then(|| c.sound.clone()),
                    degree: c.degree.clone(),
                    pushed: c.pushed,
                    spent: c.spent,
                    pending: c.pending,
                })
                .collect();
            let stat_roll_views: Vec<StatRollView> = stat_rolls
                .iter()
                .map(|sr| StatRollView {
                    entity: sr.entity.clone(),
                    key: sr.key.clone(),
                    count: sr.count,
                    sides: sr.sides,
                    bonus: sr.bonus,
                    rolls: sr.rolls.clone(),
                    amount: sr.amount,
                })
                .collect();
            // 次ターンの語りに還流する判定結果を持ち越す。
            sess.pending_checks = checks;

            let (goal_id, goal_title, goal_narration) = goal_view(&sess.state, &sess.scenario);
            // spec 32 Phase A: 語りを事後に検査する。**観測だけ** — 却下もしないし GM へ
            // 還流もしない。移動の軸は一方向なので、ここで「op が移動したか」を渡す。
            let consistency = match consistency_before {
                Some((loc_before, mut snap)) => {
                    let moved_by_op = sess.state.location != loc_before;
                    // 移動したターンは到着地の顔ぶれも「居てよい人」に足す — 出発地だけだと
                    // 移動先で迎えた人の台詞が不在発話として鳴る (2026-09-23 ユーザー報告)。
                    if moved_by_op {
                        harness::widen_present_for_move(&mut snap, &sess.state, &sess.scenario);
                    }
                    run_consistency_check(
                        app,
                        &sess.session_id,
                        snap,
                        &narration,
                        moved_by_op,
                        u64::from(sess.state.turn),
                        action.trim(),
                    )
                    .await
                }
                None => None,
            };
            TurnView {
                accepted: true,
                narration: normalize(&narration),
                segments: segment_views(&sess.scenario, &segments, sess.lang),
                rolls: rolls
                    .iter()
                    .map(|r| RollView {
                        sides: r.sides,
                        dc: r.dc,
                        result: r.result,
                        success: r.success,
                    })
                    .collect(),
                checks: check_views,
                stat_rolls: stat_roll_views,
                beats,
                attempts,
                reasons: Vec::new(),
                // 受理前にやり直した各試行の原因を author に見せる。**二種ある** —
                // 却下 (構造化理由を localize) と、出力が壊れて読めなかった場合
                // (裁定に到達していないので構造化理由が無い。捨てると空欄が出る)。
                retries: retries
                    .iter()
                    .map(|c| match c {
                        harness::RetryCause::Rejected(rs) => {
                            rs.iter().map(|r| r.localize(sess.lang)).collect()
                        }
                        harness::RetryCause::Malformed { detail } => {
                            vec![format!("出力が壊れて読めなかった (再提出させた): {detail}")]
                        }
                    })
                    .collect(),
                state: state_view(&sess.state, &sess.scenario, &sess.history, &sess.viewer_entity()),
                goal_reached: is_goal(&sess.state, &sess.scenario),
                goal_id,
                goal_title,
                goal_narration,
                background: effective_background(sess),
                bgm: bgm_for(&sess.scenario, &sess.state),
                present_characters: present_characters(&sess.scenario, &sess.state),
                transition: None,
                cache: sess.client.cache_stat(),
                new_synopsis: Vec::new(), // 圧縮ジョブの後に差分で埋める
                new_log: Vec::new(),
                epilogue: None, // 終端判定の後に埋める (spec 11)
                facts: None, // GM は既成事実を書かない (ユーザー編集のみが変える)
                facts_policy: facts_policy_str(sess.scenario.facts_policy),
                map: map_view(&sess.scenario, &sess.state, &sess.history),
                // spec 18 Phase B: 決断つき判定が凍結されたらパネル素材を載せる。
                decision: decision_view(&sess.state, &sess.scenario),
                // spec 18 Phase C: attempt_contest で対決が開いたらパネル素材を載せる。
                contest: contest_view(&sess.state, &sess.scenario),
                consistency,
            }
        }
        // 却下ターンは検査しない — `Rejected` は narration を持たず (物語は進んでいない)、
        // 検査対象そのものが存在しない。
        TurnOutcome::Rejected { last_reasons, attempts } => TurnView {
            accepted: false,
            narration: String::new(),
            segments: Vec::new(),
            rolls: Vec::new(),
            checks: Vec::new(),
            stat_rolls: Vec::new(),
            beats: Vec::new(),
            attempts,
            reasons: last_reasons.iter().map(|r| r.localize(sess.lang)).collect(),
            retries: Vec::new(),
            // 却下では state 無傷。現状スナップショットを返す。
            state: state_view(&sess.state, &sess.scenario, &sess.history, &sess.viewer_entity()),
            goal_reached: is_goal(&sess.state, &sess.scenario),
            // 却下では state 不変ゆえ goal も変わらない。スナップショットとして同様に返す。
            goal_id: goal_view(&sess.state, &sess.scenario).0,
            goal_title: goal_view(&sess.state, &sess.scenario).1,
            goal_narration: goal_view(&sess.state, &sess.scenario).2,
            background: effective_background(sess),
            bgm: bgm_for(&sess.scenario, &sess.state),
            present_characters: present_characters(&sess.scenario, &sess.state),
            transition: None,
            cache: sess.client.cache_stat(),
            new_synopsis: Vec::new(),
            new_log: Vec::new(),
            epilogue: None,
            // 却下では GM 提案は捨てられる (state 無傷と同じ扱い = 既成事実も無変化)。
            facts: None,
            facts_policy: facts_policy_str(sess.scenario.facts_policy),
            map: map_view(&sess.scenario, &sess.state, &sess.history),
            // 却下 = state 無傷 (決断があったならそのまま残っているはずだが、そもそも決断中は
            // play_turn 自体をガードで弾く)。
            decision: decision_view(&sess.state, &sess.scenario),
            contest: contest_view(&sess.state, &sess.scenario),
            consistency: None,
        },
    };

    // spec 23 Phase B: 開帳カウンタを伏せ直す (このターンのダイス行数 = rolls+checks+stat_rolls。
    // 却下は配列が空なので 0/0)。開帳の順序づけはホスト session が正 — 単騎でも同じ経路を通る。
    sess.reveal =
        RevealView::conceal(view.rolls.len() + view.checks.len() + view.stat_rolls.len());

    // --- campaign 前進 (reached → transition の結線、CLI play と同型) ---
    // goal 到達 + campaign パッケージなら、発火 GoalId で次モジュールへ state を糸通しして遷移する。
    // 駆動は LLM 非依存 (engine が決める GoalId と作者の地図だけ)。
    // spec 10: このターンで遷移契機の圧縮を回したか (回したならあふれ契機は次ターンへ譲る =
    // 1 ターン高々 1 ジョブ、失敗直後の即再試行で応答を二重に止めない)。
    let mut ran_transition_job = false;
    if view.accepted && view.goal_reached {
        if let Some(campaign) = sess.campaign.clone() {
            let from = sess.current_module.clone();
            let advance = advance_campaign_injected(
                &campaign,
                &sess.package_root,
                &sess.manifest,
                &mut sess.campaign_memory,
                &from,
                &sess.scenario,
                &sess.state,
            )
            .map_err(|e| e.to_string())?;
            // 辺が在る = 次モジュールへ (骨格だけ差し替え、状態は transition で持ち越し済)。
            // 辺が無い (advance=None) = 終端エンディング → goal_reached=true のまま = キャンペーン完了。
            if let Some(adv) = advance {
                // spec 10: 章の締めであらすじ圧縮 (章替わりマーカーを刻む前 = 新章の行を
                // 範囲に混ぜない。章題は遷移元モジュールの title)。
                let from_title = sess.scenario.title.clone();
                if let Some(job) = sess.synopsis.on_transition(&sess.history, &from_title) {
                    let _ = app.emit("synopsis-compacting", ());
                    run_synopsis_job(app, sess, &job).await;
                    ran_transition_job = true;
                }
                sess.current_module = adv.module_id;
                sess.scenario = adv.scenario;
                sess.state = adv.state;
                // 判定様式は遷移先モジュールに従う (spec 16。schema はどのみち scenario_brief と
                // 一緒に変わるのでキャッシュ影響は遷移時のみ)。
                sess.client.set_excluded_ops(harness::excluded_check_ops(&sess.scenario));
                // 新モジュール = 新しい情景。継続文脈・伏線・判定の持ち越しをリセット。
                sess.recent_narrations.clear();
                sess.last_display.clear();
                sess.pending_lore.clear();
                sess.pending_checks.clear();
                // 経緯 (chronicle) は捨てない — 章を跨いで覚えるのが眼目。章替わりを刻む。
                sess.history.push(TurnLog {
                    turn: sess.state.turn,
                    player: "（章の移り変わり）".into(),
                    summary: format!("『{}』へ移った", sess.scenario.title),
                    ..Default::default()
                });

                let description = sess
                    .scenario
                    .location(&sess.state.location)
                    .map(|l| normalize(&l.description))
                    .unwrap_or_default();
                view.transition = Some(TransitionView {
                    module_title: sess.scenario.title.clone(),
                    location: sess.state.location.clone(),
                    description,
                });
                // パネル類は遷移先を指す (goal_* は遷移元の結末のまま残す)。
                // 持続 CG は前章のものを持ち越さない (章が変われば情景も変わる = frontend が
                // 遷移ターンに CG を出さないのと同じ判断)。
                sess.sustained_cg = None;
                // spec 24: 挿絵も章を跨がない (場面世代を進め、原本を捨てる)。
                sess.scene_seq = next_scene_seq();
                sess.last_image = None;
                view.state = state_view(&sess.state, &sess.scenario, &sess.history, &sess.viewer_entity());
                view.background = effective_background(sess);
                view.bgm = bgm_for(&sess.scenario, &sess.state);
                view.present_characters =
                    present_characters(&sess.scenario, &sess.state);
                // マップは遷移先モジュールのグラフへ差し替え (history は章跨ぎで残るが
                // map_view が現 scenario の location だけに絞るので前章のノードは出ない)。
                view.map = map_view(&sess.scenario, &sess.state, &sess.history);
                // キャンペーンは続くので入力を締めない (終端は advance=None で締まる)。
                view.goal_reached = false;
            }
        }
    }

    // spec 10: あふれ契機 (+ 遷移凍結のリトライ) の圧縮。受理ターンのみ・1 ターン高々 1 ジョブ。
    if view.accepted && !ran_transition_job {
        if let Some(job) = sess.synopsis.next_job(&sess.history) {
            let _ = app.emit("synopsis-compacting", ());
            run_synopsis_job(app, sess, &job).await;
        }
    }
    // spec 10: このターンの差分を view に載せる (あらすじは append-only ゆえ frontend は push のみ)。
    view.new_synopsis = sess.synopsis.entries[syn_before..].iter().map(synopsis_view).collect();
    view.new_log = sess.history[hist_before..].iter().map(log_line_view).collect();

    // オートセーブ (spec 07 Phase C): 受理ターン + campaign 遷移が全て確定したこの地点で書く。
    // 却下では書かない (state 無傷 = セーブも不変)。失敗は警告のみ (救済機構が本体を殺さない)。
    if view.accepted {
        autosave(app, sess);
    }

    // --- エピローグ (spec 11): 到達 + 終端 + 指示あり ---
    // 「いつ」は engine (reached_goal)、「何を」は LLM。終端 = campaign なら advance 辺なし
    // (遷移していれば上の campaign 前進が goal_reached=false にしている)。**autosave の後**に
    // 生成する = 生成の失敗・クラッシュがセーブを巻き込まない。成功したときだけ本文を
    // session に置いて**もう一度** autosave する (2026-09-19、終幕後に読み返せるように)。
    // 失敗は skip — 結末文 + バナーの従来表示へフォールバック (narration が土台、非致命)。
    if view.accepted && view.goal_reached {
        if let Some(goal) = sess.scenario.reached_goal(&sess.state) {
            if goal.epilogue_prompt.as_deref().is_some_and(|p| !p.trim().is_empty()) {
                let req = harness::build_epilogue_request(
                    &sess.scenario,
                    goal,
                    &sess.synopsis.entries,
                    &sess.history,
                    sess.last_narration(),
                );
                let _ = app.emit("epilogue-writing", ());
                let sink = Some(app.state::<UsageState>().sink());
                match write_epilogue(&sess.client, sink, &req).await {
                    Ok(text) => {
                        view.epilogue = Some(normalize(&text));
                        sess.epilogue = Some(text);
                        autosave(app, sess);
                    }
                    Err(msg) => {
                        // failures #98: eprintln だけだとリリースビルド (コンソール無し) では
                        // 結末文だけ出て黙って幕が下り、ユーザーは「生成されない」としか
                        // 見えない。`synopsis-failed` と同じ経路でトーストへ (理由込み)。
                        eprintln!("[警告] エピローグ生成に失敗 (結末文で幕): {msg}");
                        let _ = app.emit("epilogue-failed", msg);
                    }
                }
            }
        }
    }

    Ok(view)
}

/// 決断の確定結果 view (spec 18 Phase B)。frontend が最終の判定行・語り・発火ビートを
/// 会話ログへ差し込み、state パネルを更新する。
#[derive(Serialize)]
struct DecisionResultView {
    /// 最終の判定 (narration/sound/pushed/spent 込み)。プッシュは新しい出目 = 開帳カードで出す。
    check: CheckView,
    stat_rolls: Vec<StatRollView>,
    beats: Vec<BeatView>,
    /// 支払い (差分買い / プッシュ代償)。表示用。
    spent_from: Option<String>,
    spent_amount: Option<i64>,
    push_paid_from: Option<String>,
    push_paid_amount: Option<i64>,
    state: StateView,
    goal_reached: bool,
    goal_id: Option<String>,
    goal_title: Option<String>,
    goal_narration: Option<String>,
    /// 続けて次の決断が待っているか (1 ターン複数凍結時)。
    decision: Option<DecisionView>,
    map: MapView,
}

/// 決断 (受け入れ / プッシュ / 差分買い) を確定する (spec 18 Phase B)。
///
/// LLM を呼ばない「プレイヤー op」— engine が凍結していた帰結をここで原子適用する。
/// choice: "accept" | "push" | "buy" (+ degree)。確定後は autosave (正本が動いたので)。
/// 制限 (v1): 決断の帰結で campaign 遷移 goal に達しても自動遷移しない (次の通常ターンの
/// play_turn が advance する)。エピローグ生成もここでは行わない (goal バナーと結末文のみ)。
#[tauri::command]
async fn resolve_dice_decision(
    app: tauri::AppHandle,
    session: tauri::State<'_, SharedSession>,
    choice: String,
    degree: Option<String>,
) -> Result<DecisionResultView, String> {
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが開始されていません")?;

    let choice = match choice.as_str() {
        "accept" => gm_core::DecisionChoice::Accept,
        "push" => gm_core::DecisionChoice::Push,
        "buy" => gm_core::DecisionChoice::Buy {
            degree: degree.ok_or("buy には degree が必要です")?,
        },
        other => return Err(format!("不明な決断です: {other}")),
    };
    let r = gm_core::resolve_decision(&mut sess.state, &sess.scenario, choice).map_err(|e| {
        match e {
            gm_core::DecisionError::NoPending => "決断待ちの判定がありません".to_string(),
            gm_core::DecisionError::UnknownChallenge => {
                "この判定の定義が見つかりません (パッケージが更新された可能性)".to_string()
            }
            gm_core::DecisionError::NotPushable => "この判定は押せません".to_string(),
            gm_core::DecisionError::NotBuyable => "買い取れません (支払いが足りません)".to_string(),
        }
    })?;

    // spec 23 Phase B: プッシュは新しい出目 1 枚を伏せ直す (受け入れ/買いは新しいダイス無し)。
    sess.reveal = RevealView::conceal(if r.check.pushed { 1 } else { 0 });

    // 発火ビートの解決 (play_turn と同経路) と、次ターンへの語り素材の持ち越し。
    let resolved = resolve_recall(&sess.lore, &r.fired);
    sess.sustained_cg = resolve_sustained_cg(sess.sustained_cg.clone(), &resolved);
    let beat_texts: Vec<String> = resolved.iter().map(|b| b.narration.clone()).collect();
    // 継続文脈: 直前の語りに決断の結末を継ぎ足す (判定結末文・ビートを含む)。
    sess.extend_last_narration(&beat_texts, std::slice::from_ref(&r.check));
    // 経緯ログ: このターンの行に決断を併記する (中期記憶にも決断が残る)。
    if let Some(last) = sess.history.last_mut() {
        let what = if r.check.pushed {
            format!("／決断: 押して振り直し→{}", if r.check.success { "成功" } else { "失敗" })
        } else if r.check.spent > 0 {
            format!("／決断: {} を {} 払って成功に変えた",
                r.spent.as_ref().map(|(f, _)| f.as_str()).unwrap_or("代償"), r.check.spent)
        } else {
            "／決断: 失敗を受け入れた".to_string()
        };
        last.summary.push_str(&what);
    }
    // 還流: 凍結行を最終結果で差し替え (pending のままだと note から除外され GM が知らない)。
    if let Some(slot) = sess.pending_checks.iter_mut().find(|c| c.pending) {
        *slot = r.check.clone();
    }
    sess.pending_lore.extend(resolved.iter().flat_map(|b| b.recalled.clone()));

    let beats: Vec<BeatView> = resolved
        .iter()
        .map(|b| BeatView {
            narration: normalize(&b.narration),
            recalled: b.recalled.iter().map(|f| normalize(&f.text)).collect(),
            // spec 23 Phase A: アセット ID をそのまま運ぶ (解決は frontend)。
            image: b.image.clone(),
            image_mode: b.image_mode.map(|m| match m {
                ImageMode::Background => "background".to_string(),
                ImageMode::Overlay => "overlay".to_string(),
            }),
            image_hold: b.image_hold.map(|h| match h {
                ImageHold::Show => "show".to_string(),
                ImageHold::Hide => "hide".to_string(),
            }),
            sound: b.sound.clone(),
        })
        .collect();
    let check = CheckView {
        entity: r.check.entity.clone(),
        stat: r.check.stat.clone(),
        sides: r.check.sides,
        count: r.check.count,
        times: r.check.times,
        roll: r.check.roll,
        modifier: r.check.modifier,
        total: r.check.total,
        dc: r.check.dc,
        success: r.check.success,
        narration: normalize(&r.check.narration),
        sound: (!r.check.sound.is_empty()).then(|| r.check.sound.clone()),
        degree: r.check.degree.clone(),
        pushed: r.check.pushed,
        spent: r.check.spent,
        pending: false,
    };
    let stat_roll_views: Vec<StatRollView> = r
        .stat_rolls
        .iter()
        .map(|sr| StatRollView {
            entity: sr.entity.clone(),
            key: sr.key.clone(),
            count: sr.count,
            sides: sr.sides,
            bonus: sr.bonus,
            rolls: sr.rolls.clone(),
            amount: sr.amount,
        })
        .collect();

    // 決断で正本が動いた → autosave (受理ターンと同じ流儀。失敗は警告のみ)。
    autosave(&app, sess);

    let (goal_id, goal_title, goal_narration) = goal_view(&sess.state, &sess.scenario);
    Ok(DecisionResultView {
        check,
        stat_rolls: stat_roll_views,
        beats,
        spent_from: r.spent.as_ref().map(|(f, _)| f.clone()),
        spent_amount: r.spent.as_ref().map(|(_, a)| *a),
        push_paid_from: r.push_paid.as_ref().map(|(f, _)| f.clone()),
        push_paid_amount: r.push_paid.as_ref().map(|(_, a)| *a),
        state: state_view(&sess.state, &sess.scenario, &sess.history, &sess.viewer_entity()),
        goal_reached: is_goal(&sess.state, &sess.scenario),
        goal_id,
        goal_title,
        goal_narration,
        decision: decision_view(&sess.state, &sess.scenario),
        map: map_view(&sess.scenario, &sess.state, &sess.history),
    })
}

/// 対決 1 ラウンドの結果 view (spec 18 Phase C)。
#[derive(Serialize)]
struct ContestRoundView {
    /// player の振り (success = 勝ち)。伏せカードで開く。
    player: CheckView,
    /// 相手の振り (即開示)。narration にはラウンド帰結文を載せる (表示の合流点)。
    opponent: CheckView,
    /// player 視点: win / lose / tie。
    outcome: String,
    stat_rolls: Vec<StatRollView>,
    beats: Vec<BeatView>,
    /// 決着したら Some。digest は GM へ還流した 1 行と同じ文。
    ended: Option<ContestEndView>,
    state: StateView,
    goal_reached: bool,
    goal_id: Option<String>,
    goal_title: Option<String>,
    goal_narration: Option<String>,
    /// 続いていれば Some (次ラウンドの帳簿)。決着後は None。
    contest: Option<ContestView>,
    map: MapView,
}

#[derive(Serialize)]
struct ContestEndView {
    rounds: u32,
    wins: u32,
    losses: u32,
    ties: u32,
    reason: String,
    digest: String,
}

/// 対決を 1 ラウンド進める (spec 18 Phase C)。LLM は呼ばれない (トークンゼロ)。
/// 決着時は digest を継続文脈 + 経緯ログへ併記し (次の GM ターンが読む)、autosave する。
#[tauri::command]
async fn play_contest_round(
    app: tauri::AppHandle,
    session: tauri::State<'_, SharedSession>,
) -> Result<ContestRoundView, String> {
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが開始されていません")?;

    let r = gm_core::contest_round(&mut sess.state, &sess.scenario).map_err(|e| match e {
        gm_core::ContestError::NoContest => "進行中の対決がありません".to_string(),
        gm_core::ContestError::UnknownContest => {
            "この対決の定義が見つかりません (パッケージが更新された可能性)".to_string()
        }
    })?;

    // spec 23 Phase B: player の振り 1 枚が伏せカード (相手の行は開帳後に即開示 = 数えない)。
    sess.reveal = RevealView::conceal(1);

    // 発火ビート (帰結からの連鎖)。lore 解決は play_turn と同経路。
    let resolved = resolve_recall(&sess.lore, &r.fired);
    sess.sustained_cg = resolve_sustained_cg(sess.sustained_cg.clone(), &resolved);
    sess.pending_lore.extend(resolved.iter().flat_map(|b| b.recalled.clone()));
    let beats: Vec<BeatView> = resolved
        .iter()
        .map(|b| BeatView {
            narration: normalize(&b.narration),
            recalled: b.recalled.iter().map(|f| normalize(&f.text)).collect(),
            // spec 23 Phase A: アセット ID をそのまま運ぶ (解決は frontend)。
            image: b.image.clone(),
            image_mode: b.image_mode.map(|m| match m {
                ImageMode::Background => "background".to_string(),
                ImageMode::Overlay => "overlay".to_string(),
            }),
            image_hold: b.image_hold.map(|h| match h {
                ImageHold::Show => "show".to_string(),
                ImageHold::Hide => "hide".to_string(),
            }),
            sound: b.sound.clone(),
        })
        .collect();

    let to_view = |c: &CheckOutcome, narration: &str, sound: &str| CheckView {
        entity: c.entity.clone(),
        stat: c.stat.clone(),
        sides: c.sides,
        count: c.count,
        times: c.times,
        roll: c.roll,
        modifier: c.modifier,
        total: c.total,
        dc: c.dc,
        success: c.success,
        narration: normalize(narration),
        sound: (!sound.is_empty()).then(|| sound.to_string()),
        degree: c.degree.clone(),
        pushed: false,
        spent: 0,
        pending: false,
    };
    // ラウンド帰結文/SE は相手側の行に載せる (player カード開帳 → 相手の行と同時に結末が出る)。
    let player = to_view(&r.player, "", "");
    let opponent = to_view(&r.opponent, &r.narration, &r.sound);

    // 決着: digest を GM の継続文脈 + 経緯ログへ (次ターンの語りの素)。
    let ended = r.ended.as_ref().map(|end| {
        let digest = harness::contest_digest(end);
        sess.extend_last_narration(std::slice::from_ref(&digest), &[]);
        if let Some(h) = sess.history.last_mut() {
            h.summary.push_str(&format!("／{digest}"));
        }
        ContestEndView {
            rounds: end.rounds,
            wins: end.wins,
            losses: end.losses,
            ties: end.ties,
            reason: end.reason.clone(),
            digest,
        }
    });

    // ラウンドごとに正本が動く → autosave (クラッシュしても交換の途中から再開できる)。
    autosave(&app, sess);

    let (goal_id, goal_title, goal_narration) = goal_view(&sess.state, &sess.scenario);
    let stat_roll_views = r
        .stat_rolls
        .iter()
        .map(|sr| StatRollView {
            entity: sr.entity.clone(),
            key: sr.key.clone(),
            count: sr.count,
            sides: sr.sides,
            bonus: sr.bonus,
            rolls: sr.rolls.clone(),
            amount: sr.amount,
        })
        .collect();
    Ok(ContestRoundView {
        player,
        opponent,
        outcome: r.outcome.clone(),
        stat_rolls: stat_roll_views,
        beats,
        ended,
        state: state_view(&sess.state, &sess.scenario, &sess.history, &sess.viewer_entity()),
        goal_reached: is_goal(&sess.state, &sess.scenario),
        goal_id,
        goal_title,
        goal_narration,
        contest: contest_view(&sess.state, &sess.scenario),
        map: map_view(&sess.scenario, &sess.state, &sess.history),
    })
}

// =============================================================================
// 多人数プレイの commands (spec 23 Phase B)。Phase C で RemoteTransport がこの同じ
// command 群を DataChannel 越しに叩く — B の時点では配送先が 1 人 (ホスト自身) なだけ。
// =============================================================================

/// 卓の参加者を宣言する (join フロー完了時にホスト frontend が呼ぶ)。
/// participants はセッション中不変 (契約) — 呼び直しは卓の張り直し (再接続) を意味し、
/// 入力窓はクリアされる。
#[tauri::command]
async fn set_participants(
    participants: Vec<Participant>,
    host_peer_id: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<(), String> {
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが開始されていません")?;
    validate_participants(&participants, &host_peer_id, &sess.scenario)?;
    sess.participants = participants;
    sess.host_peer = Some(host_peer_id);
    sess.pending_inputs.clear();
    Ok(())
}

/// 入力窓へ 1 人分の行動を提出する (再提出は上書き)。締切までは何度でも書き直せる。
#[tauri::command]
async fn submit_turn_input(
    peer_id: String,
    action: String,
    // pass = true なら PASS (意図して何もしない)。action は無視され定型文が入る。
    pass: Option<bool>,
    session: tauri::State<'_, SharedSession>,
) -> Result<InputStatusView, String> {
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが開始されていません")?;
    if !sess.participants.iter().any(|p| p.peer_id == peer_id) {
        return Err(format!("未知の参加者です: {peer_id}"));
    }
    // PASS (意図して何もしない) は engine 側の定型文へ寄せる — 提示層が語りの文言を
    // 持たない (i18n で揺れた文字列が prompt に混ざらない)。未提出とは別物として扱い、
    // **提出済みに数える**ので全員提出の自動締切が発火する。
    let action = if pass.unwrap_or(false) {
        harness::PASS_ACTION.to_string()
    } else {
        action.trim().to_string()
    };
    if action.is_empty() {
        return Err("行動が空です (何もしないなら PASS を押してください)".into());
    }
    sess.pending_inputs.insert(peer_id, action);
    Ok(input_status_of(&sess.participants, &sess.pending_inputs))
}

/// 入力窓の現況 (「入力待ち: ○○」表示と all_submitted 締切の判断材料)。
#[tauri::command]
async fn turn_input_status(
    session: tauri::State<'_, SharedSession>,
) -> Result<InputStatusView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    Ok(input_status_of(&sess.participants, &sess.pending_inputs))
}

/// 指定参加者向けの宛先別 state view (Phase C/D でホスト frontend がゲストへ配る
/// fan-out の原料。TurnView の他フィールドは共有でよく、差があるのは state だけ)。
#[tauri::command]
async fn state_view_for(
    peer_id: String,
    session: tauri::State<'_, SharedSession>,
) -> Result<StateView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let viewer = sess
        .participants
        .iter()
        .find(|p| p.peer_id == peer_id)
        .map(|p| p.entity_id.clone())
        .ok_or_else(|| format!("未知の参加者です: {peer_id}"))?;
    Ok(state_view(&sess.state, &sess.scenario, &sess.history, &viewer))
}

/// 進行中セッションの GameView を組み直す (spec 23 Phase C — ゲストの初期同期)。
/// 卓に join したゲストへホスト frontend が配る「いまの盤面」— `viewer` (peer_id) の
/// 宛先別 state で組み、`resumed` に直前の語りを載せる (途中から入っても情景が繋がる)。
#[tauri::command]
async fn current_game_view(
    peer_id: Option<String>,
    session: tauri::State<'_, SharedSession>,
) -> Result<GameView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    let viewer = match peer_id {
        Some(p) => sess
            .participants
            .iter()
            .find(|q| q.peer_id == p)
            .map(|q| q.entity_id.clone())
            .ok_or_else(|| format!("未知の参加者です: {p}"))?,
        None => sess.viewer_entity(),
    };
    let title = if sess.manifest.title.is_empty() {
        sess.scenario.title.clone()
    } else {
        sess.manifest.title.clone()
    };
    Ok(GameView {
        title,
        location: sess.state.location.clone(),
        description: sess
            .scenario
            .location(&sess.state.location)
            .map(|l| normalize(&l.description))
            .unwrap_or_default(),
        state: state_view(&sess.state, &sess.scenario, &sess.history, &viewer),
        background: effective_background(sess),
        bgm: bgm_for(&sess.scenario, &sess.state),
        present_characters: present_characters(&sess.scenario, &sess.state),
        cast: cast_view(&sess.scenario),
        // 途中参加のゲストにも「前回までの語り」を出す (再開と同じ器 = 情景の接続)。
        resumed: Some(ResumeView {
            turn: sess.state.turn,
            last_narration: normalize(sess.last_narration()),
            warnings: Vec::new(),
            epilogue: sess.epilogue.as_deref().map(normalize),
        }),
        warnings: Vec::new(),
        synopsis: sess.synopsis.entries.iter().map(synopsis_view).collect(),
        recent_log: {
            let upto = sess.synopsis.compressed_upto();
            sess.history.iter().filter(|l| l.turn > upto).map(log_line_view).collect()
        },
        map: map_view(&sess.scenario, &sess.state, &sess.history),
        decision: decision_view(&sess.state, &sess.scenario),
        contest: contest_view(&sess.state, &sess.scenario),
        facts: fact_views(&sess.facts),
        facts_policy: facts_policy_str(sess.scenario.facts_policy),
    })
}

/// 次の 1 枚を開帳する (spec 18 の開帳クリックの正本側)。先着勝ち = lock の獲得順。
/// 上限で飽和するので二重クリック・競合は無害 (冪等寄り)。
#[tauri::command]
async fn reveal_next(session: tauri::State<'_, SharedSession>) -> Result<RevealView, String> {
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが開始されていません")?;
    sess.reveal.advance();
    Ok(sess.reveal)
}

/// 全開帳 (演出オフ・設定切替の脱出口)。
#[tauri::command]
async fn reveal_all(session: tauri::State<'_, SharedSession>) -> Result<RevealView, String> {
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが開始されていません")?;
    sess.reveal.complete();
    Ok(sess.reveal)
}

pub fn run() {
    tauri::Builder::default()
        .manage(SharedSession::new(None))
        .manage(UsageState::default())
        .manage(GuestAssetRoot::new(None))
        .manage(EditorRoot(Mutex::new(None)))
        .manage(EditAssistCancel(std::sync::atomic::AtomicBool::new(false)))
        .manage(BuildCancel(std::sync::atomic::AtomicBool::new(false)))
        .manage(BuildJobState(Mutex::new(None)))
        .manage(BuildBudgetReply(build_job::BudgetReplySlot::default()))
        .setup(|app| {
            // 前回 set_llm_config が保存した app_data_dir/.env を読み込む (無ければ何もしない)。
            // **override で読む**: dev では main.rs の dotenvy が repo .env を先に読んでおり、
            // 非 override だと GUI で保存した設定が repo .env に毎回隠れる —「再起動すると
            // 別プロバイダに戻る」の真因。GUI の保存値 = ユーザーの最後の明示意思が唯一の真実。
            // (repo .env は CLI play 用。app_data/.env が未保存のキーは従来どおり repo 値が生きる。)
            if let Some(p) = config_env_path(app.handle()) {
                dotenvy::from_path_override(&p).ok();
            }
            // 改名 (Kataribe → Lorekeel) の一度きりの移行。**.env を読む前ではなく後**に
            // 見えると困るので順序に注意 — ここで運んでから読み直す (初回だけ二度読み)。
            if let Ok(dir) = app.path().app_data_dir() {
                let notice = rename::migrate(&dir);
                if notice.migrated {
                    if let Some(p) = config_env_path(app.handle()) {
                        dotenvy::from_path_override(&p).ok();
                    }
                }
                app.manage(notice);
                // spec 34: .env に平文で残っている鍵を資格情報ストアへ移し (読み戻して一致した
                // ものだけ .env から消す)、ストアにある鍵をプロセス env へ載せる。**.env を読んだ後**
                // でなければならない — ストアの値が .env の値 (移行前の平文・dev の repo .env) に勝つ。
                let store = secret_store::KeyringStore::new();
                if let Some(p) = config_env_path(app.handle()) {
                    for w in secret_store::migrate_env_secrets(&store, &p) {
                        eprintln!("[secret_store] {w}");
                    }
                }
                for w in secret_store::load_secrets_into_env(&store, secret_store::SECRET_ENV_KEYS) {
                    eprintln!("[secret_store] {w}");
                }
                // spec 30: 利用量 jsonl の置き場 (固定。会話ログの保存先設定には従わせない)。
                app.state::<UsageState>().set_log_path(dir.join("logs").join("usage.jsonl"));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            new_game,
            resume_game,
            play_turn,
            resolve_dice_decision,
            play_contest_round,
            list_packages,
            list_save_slots,
            reset_seed,
            resolve_asset_path,
            save_slot,
            load_slot,
            get_llm_config,
            get_profile_secrets,
            set_profile_secrets,
            delete_profile_secrets,
            secret_store_status,
            delete_all_secrets,
            set_llm_config,
            get_summary_llm_config,
            set_summary_llm_config,
            get_editor_llm_config,
            set_editor_llm_config,
            set_summary_timeout,
            get_recent_turns,
            set_recent_turns,
            usage_snapshot,
            get_dev_mode,
            set_dev_mode,
            get_jev_config,
            set_jev_config,
            load_ui_settings,
            save_ui_settings,
            rename_notice,
            fetch_site_packages,
            fetch_price_table,
            install_site_package,
            check_package_updates,
            package_is_locally_edited,
            update_site_package,
            fetch_app_update,
            open_external_url,
            get_default_log_dir,
            save_log_file,
            open_log_folder,
            get_default_image_dir,
            open_image_folder,
            get_image_api_keys,
            set_image_api_key,
            image_gen_probe,
            generate_image,
            synthesize_speech,
            save_generated_image,
            list_generated_images,
            delete_generated_image,
            export_generated_image,
            list_settings_sheets,
            set_reference_slot,
            put_reference_bytes,
            put_reference_from_asset,
            pick_generated_image,
            put_reference_from_path,
            delete_reference_slot,
            reseed_reference_stock,
            open_package_folder,
            pick_package_folder,
            open_editor,
            close_editor,
            read_editor_file,
            save_package_file,
            lint_editor_text,
            inspect_editor_package,
            editor_vocabulary,
            edit_assist_run,
            edit_assist_cancel,
            build_plan,
            build_run,
            build_apply,
            build_discard,
            build_cancel,
            build_budget_reply,
            create_editor_file,
            create_local_package,
            delete_editor_file,
            rename_editor_file,
            put_editor_media,
            replace_editor_media,
            delete_autosave,
            facts_add,
            facts_edit,
            facts_delete,
            set_participants,
            submit_turn_input,
            turn_input_status,
            play_party_turn,
            state_view_for,
            reveal_next,
            reveal_all,
            resume_from_file,
            package_content_hash,
            current_game_view,
            begin_guest_session,
            relay_upload_package,
            relay_fetch_package,
            relay_delete_package
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    /// Jev の鍵の保存 (設定「開発者」タブ、2026-09-23): 書くのは JEV_ACCOUNT_ID / JEV_API_TOKEN の
    /// **2 つだけ**で、開発者モードの ON/OFF や LLM の鍵を巻き添えにしない (有効条件は
    /// 「開発者モード ON かつ鍵あり」のまま = ここでは dev mode を書かない)。貼り付けの空白は落とす。
    #[test]
    fn jev_config_writes_only_its_two_keys_and_keeps_the_rest() {
        use super::{jev_env_updates, upsert_env};

        let u = jev_env_updates("  acct123 \n", "\ttok_abc  ");
        assert_eq!(
            u,
            vec![
                ("JEV_ACCOUNT_ID".to_string(), "acct123".to_string()),
                ("JEV_API_TOKEN".to_string(), "tok_abc".to_string()),
            ]
        );

        let dir = std::env::temp_dir().join(format!("lorekeel_jev_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".env");
        std::fs::write(&path, "LLM_API_KEY=k\nLOREKEEL_DEV_MODE=false\nJEV_ACCOUNT_ID=old\n").unwrap();
        upsert_env(&path, &u).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("LLM_API_KEY=k"), "他の鍵を壊さない: {text}");
        assert!(text.contains("LOREKEEL_DEV_MODE=false"), "開発者モードには触らない: {text}");
        assert!(text.contains("JEV_ACCOUNT_ID=acct123") && !text.contains("JEV_ACCOUNT_ID=old"), "{text}");
        assert!(text.contains("JEV_API_TOKEN=tok_abc"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 【一貫性検査の記録 (spec 32 Phase A)】jsonl は**機械が読む計器**なので、
    /// 語り本文は書かない (本文は会話ログ側にある)。1 検査 1 行で追記され、
    /// findings は閾値以下も全部載る — Phase A の目的はベースライン (分布) の測定なので、
    /// 陽性だけ残すと「何ターンに 1 回鳴るか」の分母が取れない。
    #[test]
    fn consistency_jsonl_appends_one_line_without_the_narration() {
        use super::append_consistency_line;

        let dir = std::env::temp_dir().join(format!("lorekeel_consistency_{}", std::process::id()));
        let path = dir.join("logs").join("consistency.jsonl");
        let _ = std::fs::remove_dir_all(&dir);

        let report = harness::ConsistencyReport {
            findings: vec![
                harness::Finding {
                    axis: harness::Axis::AbsentSpeaker,
                    question_id: "absent_speaker".into(),
                    score: 0.93,
                    flagged: true,
                },
                harness::Finding {
                    axis: harness::Axis::HandedUnowned,
                    question_id: "handed_unowned".into(),
                    score: 0.08,
                    flagged: false,
                },
            ],
            model: "jev-1.13.0".into(),
            prompt_tokens: 931,
            completion_tokens: 128,
        };

        append_consistency_line(&path, "1700000000001", 7, "源蔵に話しかける", &report)
            .expect("1 行目");
        append_consistency_line(&path, "1700000000001", 8, "テラスへ行く", &report)
            .expect("2 行目");
        // **同じ turn 番号でも別セッションなら区別できる**。新規ゲームで turn は 1 に戻るので、
        // session が無いと後から分母を数えられない (2026-09-21 の実データで 43 行が
        // 4 セッション混在しており、action を並べて初めて気づいた)。
        append_consistency_line(&path, "1700000009999", 7, "ここは？", &report)
            .expect("別セッションの同じ turn");

        let body = std::fs::read_to_string(&path).expect("読み戻し");
        let lines: Vec<&str> = body.lines().collect();
        assert_eq!(lines.len(), 3, "1 検査 1 行で追記される");

        let rows: Vec<serde_json::Value> = lines
            .iter()
            .map(|l| serde_json::from_str(l).expect("JSON"))
            .collect();
        assert_eq!(rows[0]["session"], "1700000000001");
        assert_eq!(rows[2]["session"], "1700000009999");
        assert_eq!(rows[0]["turn"], rows[2]["turn"], "turn は衝突しうる");
        assert_ne!(
            rows[0]["session"], rows[2]["session"],
            "session で束ねれば区別できる"
        );

        let row = &rows[0];
        assert_eq!(row["turn"], 7);
        assert_eq!(row["action"], "源蔵に話しかける");
        assert_eq!(row["model"], "jev-1.13.0");
        assert_eq!(row["prompt_tokens"], 931);
        assert!(row["t_ms"].as_u64().unwrap() > 0);

        let findings = row["findings"].as_array().expect("findings");
        assert_eq!(findings.len(), 2, "閾値以下も載せる (分布を測るため)");
        assert_eq!(findings[0]["question_id"], "absent_speaker");
        assert_eq!(findings[0]["flagged"], true);
        assert_eq!(findings[1]["flagged"], false);

        // 本文を書く欄は存在しない。
        assert!(row.get("narration").is_none(), "語り本文は計器に書かない");
        assert!(!body.contains("源蔵が顔を出した"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 【価格表の読み (spec 30 追補 2026-09-13)】prices.json は litellm 由来で欄が行ごとに揃わない —
    /// `max_input_tokens` と `cache_read_per_mtok` は無い行がある (実表 1,732 行中キャッシュ読みは 490 行)。
    /// 無い欄は None で通し、知らない欄 (cache_write) は捨て、**版が違う表・負や非数の単価は拒む**
    /// (黙って読むと間違った金額が登録に入る = 裁定 1 の「無いより悪い」側)。
    #[test]
    fn price_table_parses_optional_fields_and_rejects_bad_tables() {
        use super::parse_price_table;
        let good = r#"{"_notice":"x","version":1,"fetched":"2026-08-20","models":[
            {"key":"claude-opus-4-8","max_input_tokens":1000000,"input_per_mtok":5.0,"output_per_mtok":25.0,"cache_read_per_mtok":0.5,"cache_write_per_mtok":6.25},
            {"key":"grok-4.3","input_per_mtok":1.25,"output_per_mtok":2.5}
        ]}"#;
        let t = parse_price_table(good).unwrap();
        assert_eq!(t.fetched, "2026-08-20");
        assert_eq!(t.models.len(), 2);
        assert_eq!(t.models[0].max_input_tokens, Some(1_000_000));
        assert_eq!(t.models[0].cache_read_per_mtok, Some(0.5));
        assert_eq!(t.models[1].max_input_tokens, None);
        assert_eq!(t.models[1].cache_read_per_mtok, None);
        // 版違いは拒む (欄の意味が変わった表を黙って読まない)
        assert!(parse_price_table(r#"{"version":2,"models":[]}"#).unwrap_err().contains("版 2"));
        // 負の単価・空のキーは拒む
        assert!(parse_price_table(r#"{"version":1,"models":[{"key":"m","input_per_mtok":-1,"output_per_mtok":1}]}"#).is_err());
        assert!(parse_price_table(r#"{"version":1,"models":[{"key":" ","input_per_mtok":1,"output_per_mtok":1}]}"#).is_err());
        // 形が違う (models が無い) 本文は読めないと言う
        assert!(parse_price_table(r#"{"version":1}"#).unwrap_err().contains("形式"));
        // 構文の壊れ (実例: 手で足した行の `{` 抜け) は「壊れている」+ 行番号で言う — 型付きで一度に
        // 読むと `invalid type: string "key", expected struct PriceEntry` に化けて直す場所が分からない
        let broken = "{\"version\":1,\"models\":[
{\"key\":\"a\",\"input_per_mtok\":1,\"output_per_mtok\":1},
\"key\":\"b\",
\"input_per_mtok\":1}]}";
        let e = parse_price_table(broken).unwrap_err();
        assert!(e.contains("壊れています") && e.contains("line 3"), "{e}");
    }

    /// 【削除の返りは files と media の両方 (2026-09-04 ユーザー報告)】メディアの削除ボタンを
    /// 押しても一覧が変わらず「無反応」に見えた。真因は返りの形 — 削除は作成と同じ
    /// `files` だけの返りを使い回しており、frontend は返りをそのまま state に写すので
    /// `media` 側の一覧が古いまま残った (リネームは両方返していたので差が出た)。
    /// 削除は YAML にもメディアにも効く経路なので、返りは常に両方揃える。
    #[test]
    fn delete_view_reflects_removal_in_both_files_and_media() {
        use super::delete_editor_file_view;
        let dir = std::env::temp_dir().join(format!("lorekeel_editor_delview_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("scenarios")).unwrap();
        std::fs::create_dir_all(dir.join("images")).unwrap();
        std::fs::write(dir.join("package.yaml"), "title: t
").unwrap();
        std::fs::write(dir.join("scenarios/a.yaml"), "title: a
").unwrap();
        std::fs::write(dir.join("images/a.png"), b"PNGx").unwrap();
        std::fs::write(dir.join("images/b.png"), b"PNGx").unwrap();

        // メディアを消す → 返りの media から消え、files は無傷で載っている。
        let v = serde_json::to_value(delete_editor_file_view(&dir, "images/a.png".into(), false).unwrap()).unwrap();
        let media: Vec<&str> = v["media"].as_array().expect("削除の返りに media が無い")
            .iter().map(|e| e["rel_path"].as_str().unwrap()).collect();
        assert_eq!(media, vec!["images/b.png"], "消したメディアが一覧に残っている");
        let files: Vec<&str> = v["files"].as_array().unwrap().iter().map(|e| e["rel_path"].as_str().unwrap()).collect();
        assert_eq!(files, vec!["package.yaml", "scenarios/a.yaml"]);

        // YAML を消す → files から消え、media も同じ往復で載っている。
        let v = serde_json::to_value(delete_editor_file_view(&dir, "scenarios/a.yaml".into(), false).unwrap()).unwrap();
        let files: Vec<&str> = v["files"].as_array().unwrap().iter().map(|e| e["rel_path"].as_str().unwrap()).collect();
        assert_eq!(files, vec!["package.yaml"]);
        assert_eq!(v["media"].as_array().map(|a| a.len()), Some(1));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 【直前 K ターン逐語の設定 (2026-09-13)】表示用の解釈は「選んだ値をそのまま」、未設定は 0。
    /// 実効値は harness 側 (既定 3・上限 20) — 同じ入力で二つの解釈が食い違わないことを対で固定。
    #[test]
    fn recent_turns_setting_shows_chosen_value_and_zero_when_unset() {
        use super::recent_turns_setting;
        assert_eq!(recent_turns_setting(None), 0);
        assert_eq!(recent_turns_setting(Some("")), 0);
        assert_eq!(recent_turns_setting(Some("x")), 0);
        assert_eq!(recent_turns_setting(Some(" 5 ")), 5);
        assert_eq!(harness::parse_recent_turns(Some(" 5 ")), 5);
        assert_eq!(harness::parse_recent_turns(None), harness::RECENT_NARRATIONS_DEFAULT);
        assert_eq!(harness::parse_recent_turns(Some("")), harness::RECENT_NARRATIONS_DEFAULT, "0 = 空 = 既定");
    }

    /// 【spec 30 Phase B/C】`UsageState` は sink そのもの — LLM のイベントは役割別に累計、画像は
    /// `ImageLedger`、どちらも jsonl へ 1 イベント 1 行 (`t_ms` + `kind`、本文欄なし)。新セッションで
    /// 累計だけ消え、jsonl と置き場は残る。合計は全役割の `absorb`。
    #[test]
    fn usage_state_aggregates_by_role_appends_jsonl_and_resets_per_session() {
        use super::{image_gen, ImageLedger, LlmLedger, UsageEvent};
        let dir = std::env::temp_dir().join(format!("lorekeel_usage_{}", std::process::id()));
        let path = dir.join("logs").join("usage.jsonl");
        let _ = std::fs::remove_dir_all(&dir);
        let st = super::UsageState::default();
        st.set_log_path(path.clone());
        let sink = st.sink();
        let u = |p: u64, c: u64| llm_client::Usage { prompt: p, completion: c, cache_read: 0, cost_usd: None };
        sink(&UsageEvent::Llm { role: "gm".into(), model_id: "m1".into(), usage: u(1000, 100) });
        sink(&UsageEvent::Llm { role: "gm".into(), model_id: "m1".into(), usage: u(1200, 50) });
        sink(&UsageEvent::Llm { role: "editor".into(), model_id: "m2".into(), usage: u(300, 30) });
        st.record_image("openai", &image_gen::ImageUsage { count: 1, prompt_tokens: Some(272), completion_tokens: Some(1056), elapsed_sec: 24.8 });
        st.record_image("comfy", &image_gen::ImageUsage { count: 1, prompt_tokens: None, completion_tokens: None, elapsed_sec: 12.0 });

        let snap = st.snapshot();
        let roles: Vec<(&str, &str, u64, u64)> =
            snap.llm.iter().map(|r| (r.role.as_str(), r.model_id.as_str(), r.ledger.requests, r.ledger.completion_tokens)).collect();
        assert_eq!(roles, vec![("editor", "m2", 1, 30), ("gm", "m1", 2, 150)], "役割別 (BTreeMap 順)");
        assert_eq!((snap.total.requests, snap.total.prompt_tokens, snap.total.completion_tokens), (3, 2500, 180), "合計は absorb");
        assert_eq!((snap.image.requests, snap.image.count, snap.image.prompt_tokens, snap.image.completion_tokens), (2, 2, 272, 1056));
        assert!((snap.image.elapsed_sec - 36.8).abs() < 1e-9);

        let text = std::fs::read_to_string(&path).expect("jsonl が書かれる");
        let lines: Vec<serde_json::Value> = text.lines().map(|l| serde_json::from_str(l).expect("1 行 1 JSON")).collect();
        assert_eq!(lines.len(), 5, "1 イベント 1 行");
        assert!(lines.iter().all(|v| v["t_ms"].as_u64().unwrap_or(0) > 1_600_000_000_000), "unix ミリ秒");
        assert_eq!(lines[0]["kind"], "llm");
        assert_eq!(lines[0]["usage"]["completion"], 100);
        assert_eq!(lines[4]["kind"], "image");
        assert_eq!(lines[4]["provider"], "comfy");
        assert!(lines[4]["prompt_tokens"].is_null());
        assert!(text.lines().all(|l| !l.contains("messages") && !l.contains("prompt_text")), "本文は書かない");

        st.reset_session();
        let snap = st.snapshot();
        assert!(snap.llm.is_empty() && snap.total == LlmLedger::default() && snap.image == ImageLedger::default(), "累計だけ消える");
        sink(&UsageEvent::Llm { role: "gm".into(), model_id: "m1".into(), usage: u(10, 1) });
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 6, "jsonl は追記のまま (セッションを跨いで消えない)");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 【要約タイムアウトの独立性 (2026-09-01)】あらすじの待ち時間 (`SUMMARY_LLM_TIMEOUT_SECS`) を
    /// プロファイル選択 (`set_summary_llm_config`) と**別の command** に分けた理由の固定。
    ///
    /// 「GM と同じ」に戻す保存は base_url / model / api_key を**全部空**で書くので、同じ command に
    /// 相乗りさせるとタイムアウトの指定が巻き添えで消える (画面には何も出ず、次の長い章で
    /// また 60 秒で落ちるまで気づけない沈黙の後退)。`upsert_env` が触るのは渡したキーだけ、を
    /// 両向きで固定する。あわせて **0 = 空 = harness の既定** (既定値を app 側に焼かない) も。
    #[test]
    fn summary_timeout_and_profile_do_not_clobber_each_other() {
        use super::upsert_env;
        let dir = std::env::temp_dir().join(format!("lorekeel_env_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".env");
        let _ = std::fs::remove_file(&path);

        // ① タイムアウトを 300 秒に。
        upsert_env(&path, &[("SUMMARY_LLM_TIMEOUT_SECS".into(), "300".into())]).unwrap();
        // ② そのあと「GM と同じ」= プロファイル 3 欄を空で保存 (set_summary_llm_config と同じ列)。
        upsert_env(
            &path,
            &[
                ("SUMMARY_LLM_BASE_URL".into(), String::new()),
                ("SUMMARY_LLM_MODEL".into(), String::new()),
                ("SUMMARY_LLM_API_KEY".into(), String::new()),
            ],
        )
        .unwrap();
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(body.contains("SUMMARY_LLM_TIMEOUT_SECS=300"), "待ち時間が巻き添えで消えない: {body}");

        // ③ 逆向き: 待ち時間を既定へ戻しても (0 = 空)、プロファイル欄は触らない。
        upsert_env(&path, &[("SUMMARY_LLM_MODEL".into(), "cheap-model".into())]).unwrap();
        upsert_env(&path, &[("SUMMARY_LLM_TIMEOUT_SECS".into(), String::new())]).unwrap();
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(body.contains("SUMMARY_LLM_MODEL=cheap-model"), "モデルが巻き添えで消えない: {body}");
        assert!(
            body.contains("SUMMARY_LLM_TIMEOUT_SECS=
") || body.trim_end().ends_with("SUMMARY_LLM_TIMEOUT_SECS="),
            "0 は空を書く (= harness の既定 SYNOPSIS_TIMEOUT_SECS へ戻る。app 側に既定値を焼かない): {body}"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// 【AI 編集用プロファイルの独立性 (2026-09-07)】`EDITOR_LLM_*` の GUI 化はあらすじ用と
    /// 同じ書き込み実体を通るので、書く列が prefix の 3 欄だけであること = SUMMARY 側の 3 欄と
    /// `SUMMARY_LLM_TIMEOUT_SECS` に触らないことを、純関数 `profile_env_updates` と実ファイルの
    /// 両方で固定する。片方を「GM と同じ」(全欄空) に戻してももう片方は残る。
    #[test]
    fn editor_and_summary_profiles_do_not_clobber_each_other() {
        use super::{profile_env_updates, upsert_env};
        let ed = profile_env_updates("EDITOR", "https://x/v1".into(), "m".into(), "k".into());
        let keys: Vec<&str> = ed.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["EDITOR_LLM_BASE_URL", "EDITOR_LLM_MODEL", "EDITOR_LLM_API_KEY"]);

        let dir = std::env::temp_dir().join(format!("lorekeel_env_editor_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".env");
        let _ = std::fs::remove_file(&path);
        upsert_env(&path, &[("SUMMARY_LLM_TIMEOUT_SECS".into(), "300".into())]).unwrap();
        upsert_env(&path, &profile_env_updates("SUMMARY", "".into(), "cheap".into(), "".into())).unwrap();
        upsert_env(&path, &ed).unwrap();
        // 編集用を「GM と同じ」へ戻す = 3 欄空。あらすじ側と待ち時間は無傷。
        upsert_env(&path, &profile_env_updates("EDITOR", "".into(), "".into(), "".into())).unwrap();
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(body.contains("SUMMARY_LLM_MODEL=cheap"), "{body}");
        assert!(body.contains("SUMMARY_LLM_TIMEOUT_SECS=300"), "{body}");
        assert!(!body.contains("EDITOR_LLM_MODEL=m"), "{body}");
        let _ = std::fs::remove_file(&path);
    }

    /// 【持続 CG の畳み込み (2026-07-28)】`image_hold: show` で立ち `hide` で消える。
    ///
    /// - **多重 show は差し替え** (後勝ち) — 前の CG は自動的に降りる。CG は背景の上書きなので
    ///   同時に二枚は在り得ず、「前のを消してから出す」を作者に書かせない。
    /// - `hide` に `image` を併記した場合は**表示中のものと一致するときだけ**消す
    ///   (別の CG に差し替わった後に古い取り消しが飛んできても暴発しない)。
    /// - `image_hold` 省略のビート (瞬間 CG) は持続値を動かさない。
    #[test]
    fn sustained_cg_folds_show_and_hide_in_order() {
        use super::*;
        let beat = |image: Option<&str>, hold: Option<gm_core::ImageHold>| FiredBeat {
            id: "t".into(),
            narration: String::new(),
            recalled: Vec::new(),
            image: image.map(String::from),
            image_mode: None,
            image_hold: hold,
            sound: None,
        };
        let show = |i: &str| beat(Some(i), Some(gm_core::ImageHold::Show));
        let hide_any = || beat(None, Some(gm_core::ImageHold::Hide));
        let hide = |i: &str| beat(Some(i), Some(gm_core::ImageHold::Hide));
        let flash = |i: &str| beat(Some(i), None);

        assert_eq!(resolve_sustained_cg(None, &[show("a.webp")]), Some("a.webp".into()));
        // 多重 show = 差し替え (後勝ち)。
        assert_eq!(
            resolve_sustained_cg(Some("a.webp".into()), &[show("b.webp")]),
            Some("b.webp".into()),
            "後から出した CG が前のを置き換える"
        );
        // 瞬間 CG は持続値に触らない。
        assert_eq!(
            resolve_sustained_cg(Some("a.webp".into()), &[flash("x.webp")]),
            Some("a.webp".into()),
            "image_hold 省略のビートは持続 CG を動かさない"
        );
        // hide: 名指し一致で消える / 不一致は無視 / 無指定は何でも消す。
        assert_eq!(resolve_sustained_cg(Some("a.webp".into()), &[hide("a.webp")]), None);
        assert_eq!(
            resolve_sustained_cg(Some("b.webp".into()), &[hide("a.webp")]),
            Some("b.webp".into()),
            "差し替わった後の古い取り消しは暴発しない"
        );
        assert_eq!(resolve_sustained_cg(Some("b.webp".into()), &[hide_any()]), None);
        // 同じ settle 内は authored 順で最後が勝つ (決定論)。
        assert_eq!(resolve_sustained_cg(None, &[show("a.webp"), hide_any()]), None);
        assert_eq!(
            resolve_sustained_cg(None, &[hide_any(), show("a.webp")]),
            Some("a.webp".into())
        );
    }

    use super::{meta_matches_site, normalize_path, normalize_site_url};

    /// 【CSP がノックサーバーへの WebSocket を通すこと (spec 23)】
    ///
    /// **開発ビルドでは CSP が効かない** — `devUrl` の間は画面を Vite が配るので、
    /// Tauri が自分で配る本番だけに CSP が乗る。つまり CSP 由来の破れは
    /// `npm run tauri dev` では絶対に再現せず、**インストールした exe で初めて出る**
    /// (2026-07-23 実測: dev は繋がるがリリースだけ「ノックサーバーに接続できません」)。
    /// 人が dev で気づけない層なので、設定の字面をここで固定する。
    ///
    /// 部屋コードの配送先はユーザーが差し替えられる (契約 `knock_hosting` = 信頼点を
    /// 自前ホストできることが安全装置) ので、単一ホストの allowlist にはできない。
    #[test]
    fn csp_allows_websocket_to_a_user_configurable_knock_server() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json");
        let csp = conf["app"]["security"]["csp"]
            .as_str()
            .expect("csp が宣言されていること");
        let connect = csp
            .split(';')
            .map(str::trim)
            .find(|d| d.starts_with("connect-src"))
            .expect("connect-src ディレクティブ");
        // `default-src` に落ちず connect-src が明示されている以上、ここに無い scheme は
        // 全て遮断される (WebSocket も connect-src の管轄)。
        assert!(
            connect.contains("wss:"),
            "TLS の WebSocket を通さないと公式・自前ホストどちらのノックサーバーにも繋がらない: {connect}"
        );
        assert!(
            connect.contains("ws://localhost:*") && connect.contains("ws://127.0.0.1:*"),
            "手元で knock を立てて試す経路 (平文 ws) も通しておく: {connect}"
        );
    }

    /// 【SSRF 遮断 (spec 17 rev2 A-4)】照会に出るのは**現在設定の siteUrl と一致する
    /// 出所メタだけ**。細工メタ (別サイト) を手動配置されても、Kataribe が触りに行く先は
    /// 常にユーザー自身が登録したサイトに限られる。末尾スラッシュの揺れは吸収する。
    #[test]
    fn only_meta_from_the_configured_site_is_queried() {
        let site = normalize_site_url("https://kataribe.outcasts.jp/").unwrap();
        let meta = |url: &str| super::update::SourceMeta {
            site_url: url.to_string(),
            id: "id".into(),
            version: None,
            content_hash: "h".into(),
            tree_hash: "t".into(),
            installed_at_unix: 0,
        };
        assert!(meta_matches_site(&meta("https://kataribe.outcasts.jp"), &site));
        assert!(
            meta_matches_site(&meta("https://kataribe.outcasts.jp/"), &site),
            "末尾スラッシュの揺れは吸収する"
        );
        assert!(
            !meta_matches_site(&meta("https://evil.example"), &site),
            "別サイト由来のメタは照会に出ない"
        );
        assert!(
            !meta_matches_site(&meta("https://kataribe.outcasts.jp.evil.example"), &site),
            "前方一致では通さない (部分文字列の罠)"
        );

        // 【公式書庫の別名 (2026-09-01)】改名で lorekeel.outcasts.jp を足し旧ホストは
        // 残した。既定サイトを新ホストへ替えると、旧メタを持つパッケージの更新照会が
        // **沈黙で**止まる (照会の失敗はすべて沈黙 = 誰も気づけない) ので、2 ホストは
        // 同一実体として扱う。**両向き**に効くことを固定する。
        let lorekeel = normalize_site_url("https://lorekeel.outcasts.jp").unwrap();
        assert!(
            meta_matches_site(&meta("https://kataribe.outcasts.jp"), &lorekeel),
            "旧ホストで取得したパッケージは新既定でも更新照会に載る"
        );
        assert!(
            meta_matches_site(&meta("https://lorekeel.outcasts.jp"), &site),
            "新ホストで取得したパッケージは旧設定のままでも載る"
        );
        // 別名は**完全一致の表引き**であって置換ではない — 接尾辞細工は通らないまま。
        assert!(
            !meta_matches_site(&meta("https://lorekeel.outcasts.jp.evil.example"), &lorekeel),
            "新ホスト名の接尾辞細工も通さない"
        );
        assert!(
            !meta_matches_site(&meta("https://kataribe.outcasts.jp"), &normalize_site_url("https://other.example").unwrap()),
            "無関係なサイトを設定している人には別名は効かない"
        );
    }
    use std::path::{Path, PathBuf};

    /// 【spec 35 Phase C: 段の view】地の文は名前が空、登場人物の台詞は id・表示名・アイコンの ID、
    /// 名もない人物はラベルを名前にして speaker と icon は空。表示名が空の人物は id を名前にする。
    /// 本文の literal `\n` は従来の語りと同じく実改行へ (#16)。
    #[test]
    fn segment_views_carry_name_and_icon_from_the_scenario() {
        let sc = gm_core::Scenario::from_yaml(
            "title: t\nstart: a\nallowed_flags: []\ngoal: { kind: always }\n\
             characters:\n  rinka: { name: 凛花, icon: rinka.webp }\n  nameless: {}\n\
             locations:\n  a: { description: x, exits: [] }\n",
        )
        .unwrap();
        use gm_core::{ResolvedSegment, Speaker};
        let segs = vec![
            ResolvedSegment { speaker: None, text: "霧が出た。\\n静かだ。".into() },
            ResolvedSegment { speaker: Some(Speaker::Entity("rinka".into())), text: "遅いわね".into() },
            ResolvedSegment { speaker: Some(Speaker::Extra("店員".into())), text: "毎度".into() },
            ResolvedSegment { speaker: Some(Speaker::Entity("nameless".into())), text: "…".into() },
        ];
        let v = super::segment_views(&sc, &segs, gm_core::Lang::Ja);
        assert_eq!(v[0], super::SegmentView { speaker: None, name: String::new(), icon: None, text: "霧が出た。\n静かだ。".into() });
        assert_eq!(v[1], super::SegmentView { speaker: Some("rinka".into()), name: "凛花".into(), icon: Some("rinka.webp".into()), text: "遅いわね".into() });
        assert_eq!(v[2], super::SegmentView { speaker: None, name: "店員".into(), icon: None, text: "毎度".into() });
        assert_eq!(v[3].name, "nameless", "表示名が空なら id");
        let cast = super::cast_view(&sc);
        assert_eq!(cast.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), vec!["nameless", "rinka"]);
    }

    /// 【主人公の吹き出し (2026-10-16)】主人公 (`player`) の段は主人公の名前と顔アイコンで出す
    /// (登場人物の表から引くと名前が `player`・アイコン無しになっていた)。名前が空なら「あなた」/「You」。
    #[test]
    fn segment_views_give_the_protagonist_name_and_icon() {
        let mut sc = gm_core::Scenario::from_yaml(
            "title: t\nstart: a\nallowed_flags: []\ngoal: { kind: always }\n\
             protagonist: { name: ゆうじ, icon: yuji.webp }\n\
             locations:\n  a: { description: x, exits: [] }\n",
        )
        .unwrap();
        use gm_core::{ResolvedSegment, Speaker};
        let segs = vec![ResolvedSegment { speaker: Some(Speaker::Entity("player".into())), text: "行くぞ".into() }];
        let v = super::segment_views(&sc, &segs, gm_core::Lang::Ja);
        assert_eq!(
            v[0],
            super::SegmentView { speaker: Some("player".into()), name: "ゆうじ".into(), icon: Some("yuji.webp".into()), text: "行くぞ".into() }
        );
        sc.protagonist.name = String::new();
        assert_eq!(super::segment_views(&sc, &segs, gm_core::Lang::Ja)[0].name, "あなた");
        assert_eq!(super::segment_views(&sc, &segs, gm_core::Lang::En)[0].name, "You");
    }

    /// 【本人未知属性の UI 秘匿 + 場所表示名 (2026-07-08)】`hidden_attributes` はプレイヤー UI
    /// から**本人分も含め**落ちる (secret は本人分は見える、の一段上)。`Location.title` は
    /// `StateView.location_title` として出る (空なら frontend が id へフォールバック)。
    #[test]
    fn state_view_drops_hidden_attributes_even_for_player_and_surfaces_location_title() {
        let sc = gm_core::Scenario::from_yaml(concat!(
            "title: t\nstart: v\n",
            "initial_attributes: { クラス: 剣士, 真の正体: 吸血鬼 }\n",
            "secret_attributes: [クラス]\n",
            "hidden_attributes: [真の正体]\n",
            "locations: { v: { title: 宿屋の広間, description: d, items: {}, exits: [] } }\n",
            "goal: { kind: always }\n"
        ))
        .unwrap();
        assert!(sc.validate().is_empty(), "{:?}", sc.validate());
        let s = sc.initial_state(1);
        let view = super::state_view(&s, &sc, &[], gm_core::PLAYER);

        let player = view.entities.iter().find(|e| e.id == "player").expect("player が居る");
        assert!(
            player.attributes.iter().any(|a| a.key == "クラス"),
            "secret 属性は本人分は見える (人狼の自役職と同じ)"
        );
        assert!(
            !player.attributes.iter().any(|a| a.key == "真の正体"),
            "hidden 属性は本人分も UI から落ちる (当人すら知らない)"
        );
        assert_eq!(view.location, "v", "id は機械用のまま");
        assert_eq!(view.location_title, "宿屋の広間", "表示名が DTO に出る");
    }

    /// 【spec 23 Phase B 宛先別 view】secret 属性は **viewer 本人の分だけ**通る —
    /// 仲間を操作するゲストには自分の秘密だけが載り、主人公や他の仲間の秘密は
    /// DTO 段階で落ちる (ネットに乗る前に落とす。frontend で隠すのは秘匿ではない)。
    /// hidden 属性 (本人未知) は viewer が誰でも全員分落ちたまま。
    #[test]
    fn state_view_filters_secret_attributes_per_viewer() {
        let sc = gm_core::Scenario::from_yaml(concat!(
            "title: t\nstart: v\n",
            "initial_attributes: { 役職: 人狼, 呪い: 有 }\n",
            "characters:\n",
            "  alice: { name: アリス, attributes: { 役職: 占い師, 呪い: 無 } }\n",
            "secret_attributes: [役職]\n",
            "hidden_attributes: [呪い]\n",
            "locations: { v: { description: d, present: [alice], items: {}, exits: [] } }\n",
            "goal: { kind: always }\n"
        ))
        .unwrap();
        assert!(sc.validate().is_empty(), "{:?}", sc.validate());
        let s = sc.initial_state(1);

        let role_of = |view: &super::StateView, id: &str| {
            view.entities
                .iter()
                .find(|e| e.id == id)
                .map(|e| e.attributes.iter().any(|a| a.key == "役職"))
                .unwrap_or(false)
        };

        // viewer = alice を操作するゲスト: alice の秘密は見え、player の秘密は落ちる。
        let for_alice = super::state_view(&s, &sc, &[], "alice");
        assert!(role_of(&for_alice, "alice"), "viewer 本人 (alice) の secret は見える");
        assert!(!role_of(&for_alice, "player"), "他人 (player) の secret は DTO 段階で落ちる");

        // viewer = 主人公 (従来挙動の回帰): 自分の分だけ。
        let for_player = super::state_view(&s, &sc, &[], gm_core::PLAYER);
        assert!(role_of(&for_player, "player"));
        assert!(!role_of(&for_player, "alice"));

        // hidden (本人未知) は viewer が誰でも全員分落ちる。
        for view in [&for_alice, &for_player] {
            assert!(
                view.entities.iter().all(|e| e.attributes.iter().all(|a| a.key != "呪い")),
                "hidden 属性はどの宛先にも出ない"
            );
        }
    }

    /// 【spec 23 上段所持品】状態タブ上段の「所持品」は viewer 本人の物 — 仲間を操作する
    /// ゲストは自分の操作キャラの所持品を見る (単騎は viewer=player で従来どおり)。
    #[test]
    fn state_view_top_inventory_follows_viewer() {
        let sc = gm_core::Scenario::from_yaml(concat!(
            "title: t\nstart: v\n",
            "party: [alice]\n",
            "initial_inventory: [地図]\n",
            "characters:\n",
            "  alice: { name: アリス, inventory: [鍵] }\n",
            "locations: { v: { description: d, present: [alice], items: {}, exits: [] } }\n",
            "goal: { kind: always }\n"
        ))
        .unwrap();
        assert!(sc.validate().is_empty(), "{:?}", sc.validate());
        let s = sc.initial_state(1);

        // viewer = 主人公: 上段は主人公の所持品 (単騎の従来挙動の回帰)。
        let for_player = super::state_view(&s, &sc, &[], gm_core::PLAYER);
        assert_eq!(for_player.inventory, vec!["地図".to_string()]);

        // viewer = alice を操作するゲスト: 上段は alice 自身の所持品 (PLAYER 固定なら「地図」で落ちる)。
        let for_alice = super::state_view(&s, &sc, &[], "alice");
        assert_eq!(for_alice.inventory, vec!["鍵".to_string()]);
    }

    /// 【spec 23 Phase B participants の門番】宣言の検証: 重複 peer/entity・幻 entity・
    /// 主人公スロットちょうど 1 行・ホスト在籍、を弾く (閉世界の宣言检査と同じ向き)。
    #[test]
    fn validate_participants_enforces_shape() {
        let sc = gm_core::Scenario::from_yaml(concat!(
            "title: t\nstart: v\n",
            "characters: { alice: { name: アリス } }\n",
            "party: [alice]\n",
            "locations: { v: { description: d, items: {}, exits: [] } }\n",
            "goal: { kind: always }\n"
        ))
        .unwrap();
        let p = |peer: &str, ent: &str| super::Participant {
            peer_id: peer.into(),
            entity_id: ent.into(),
            display_name: peer.to_uppercase(),
        };

        // 正常形: ホスト=主人公 + 仲間 1。
        let ok = vec![p("h", "player"), p("g", "alice")];
        assert!(super::validate_participants(&ok, "h", &sc).is_ok());
        // ホスト=player 固定 (2026-07-24 決定 3 改訂): ホストが仲間を執る卓は拒否。
        assert!(
            super::validate_participants(&ok, "g", &sc).is_err(),
            "ホストは主人公固定 — 仲間を操作する卓は拒否"
        );

        // 空 / peer 重複 / entity 重複 / 幻 entity / 主人公 0 or 2 / ホスト不在。
        assert!(super::validate_participants(&[], "h", &sc).is_err(), "空は拒否");
        assert!(
            super::validate_participants(&[p("h", "player"), p("h", "alice")], "h", &sc).is_err(),
            "peer_id 重複は拒否"
        );
        assert!(
            super::validate_participants(&[p("h", "player"), p("g", "player")], "h", &sc).is_err(),
            "同じ entity の二重操作は拒否 (主人公 2 行もこれで落ちる)"
        );
        assert!(
            super::validate_participants(&[p("h", "player"), p("g", "bob")], "h", &sc).is_err(),
            "party に無い entity は拒否 (閉世界 = ロスター外は割り当て不可)"
        );
        assert!(
            super::validate_participants(&[p("g", "alice")], "g", &sc).is_err(),
            "主人公スロット 0 は拒否"
        );
        assert!(
            super::validate_participants(&ok, "x", &sc).is_err(),
            "ホストが参加者に居なければ拒否"
        );
    }

    /// 【spec 23 Phase B 開帳カウンタ】単調に進み、上限で飽和する (二重クリック・競合は無害)。
    /// 先着勝ちの順序づけは session lock の獲得順 — カウンタ自体は増えるだけで巻き戻らない。
    #[test]
    fn reveal_counter_advances_monotonically_and_saturates() {
        let mut r = super::RevealView::conceal(2);
        assert_eq!((r.revealed, r.total), (0, 2), "伏せ直しは 0/total");
        r.advance();
        assert_eq!(r.revealed, 1);
        r.advance();
        assert_eq!(r.revealed, 2);
        r.advance();
        assert_eq!(r.revealed, 2, "上限で飽和 (過剰クリックは何もしない)");
        let mut all = super::RevealView::conceal(3);
        all.complete();
        assert_eq!(all.revealed, 3, "全開帳 (演出オフの脱出口)");
    }

    /// 【spec 23 Phase B 入力窓】提出済み/未提出の区分けは participants の宣言順で安定
    /// (「入力待ち: ○○」表示と all_submitted 締切の判断材料)。
    #[test]
    fn input_status_partitions_by_submission_in_declaration_order() {
        let parts = vec![
            super::Participant { peer_id: "h".into(), entity_id: "player".into(), display_name: "A".into() },
            super::Participant { peer_id: "g1".into(), entity_id: "alice".into(), display_name: "B".into() },
            super::Participant { peer_id: "g2".into(), entity_id: "bob".into(), display_name: "C".into() },
        ];
        let mut inputs = std::collections::BTreeMap::new();
        inputs.insert("g1".to_string(), "見張る".to_string());
        let st = super::input_status_of(&parts, &inputs);
        assert_eq!(st.submitted, vec!["g1"], "提出済みだけが submitted");
        assert_eq!(st.waiting, vec!["h", "g2"], "未提出は宣言順で waiting");
    }

    /// 【更新判定 PoC (2026-07-15)】`/api/app` の version と現在版 (git タグ) の比較。
    /// `v` 前置・成分長の違い・非数値サフィックスに寛容で、真に新しい時だけ true。
    #[test]
    fn is_newer_detects_available_update_across_formats() {
        use super::is_newer;
        // 配布版が新しい → 更新あり (v 前置の有無混在も比較できる)。
        assert!(is_newer("v0.3.3", "v0.3.2"), "patch 上がり");
        assert!(is_newer("0.4.0", "v0.3.9"), "minor 上がり (v 前置混在)");
        assert!(is_newer("v1.0.0", "v0.9.9"), "major 上がり");
        // 同値・古い → 更新なし。
        assert!(!is_newer("v0.3.3", "v0.3.3"), "同一版は通知しない");
        assert!(!is_newer("v0.3", "v0.3.0"), "0.3 と 0.3.0 は同値 (0 埋め)");
        assert!(!is_newer("v0.3.2", "v0.3.3"), "現在版の方が新しければ通知しない");
        // 非数値サフィックスは数字先頭だけ採る (0-rc1 → 0)。プレリリース序列は扱わない割り切り。
        assert!(is_newer("v0.4.1", "v0.4.0-rc1"), "0-rc1 は patch 0 扱い → 0.4.1 が新しい");
        assert!(!is_newer("v0.4.0-rc2", "v0.4.0"), "0-rc2 も patch 0 扱い → 同値で通知しない");
    }

    /// エピローグは利用量ログに `epilogue` で載り、GM の client の計器 (キャッシュの警告・
    /// コンテキストの使用率) に混ざらない (2026-12-01)。旧形は GM の client で書いていたので
    /// `gm` に記録され、結末を見直した夜の「毎ターン後の 7k」をログから見分けられなかった。
    /// 本物の HTTP を 1 往復通す (偽の応答を返すローカルサーバ)。
    #[tokio::test]
    async fn epilogue_is_logged_under_its_own_role_and_leaves_gm_counters_alone() {
        use super::{LlmClient, LlmConfig, UsageEvent, UsageSink};
        use std::io::{Read, Write};
        use std::sync::Arc;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            let head_end = loop {
                let n = s.read(&mut chunk).unwrap();
                buf.extend_from_slice(&chunk[..n]);
                if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break i + 4;
                }
            };
            let head = String::from_utf8_lossy(&buf[..head_end]).to_ascii_lowercase();
            let len: usize = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .map(|v| v.trim().parse().unwrap())
                .unwrap_or(0);
            while buf.len() < head_end + len {
                let n = s.read(&mut chunk).unwrap();
                buf.extend_from_slice(&chunk[..n]);
            }
            let body = r#"{"choices":[{"index":0,"message":{"role":"assistant","content":"そして二人は島を出た。"},"finish_reason":"stop"}],"usage":{"prompt_tokens":7000,"completion_tokens":900}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            s.write_all(resp.as_bytes()).unwrap();
        });

        let seen: Arc<std::sync::Mutex<Vec<String>>> = Arc::default();
        let sink: UsageSink = {
            let seen = seen.clone();
            Arc::new(move |e: &UsageEvent| {
                if let UsageEvent::Llm { role, .. } = e {
                    seen.lock().unwrap().push(role.clone());
                }
            })
        };
        let gm = LlmClient::new(LlmConfig::new(base, "sk-test", "test-model"))
            .unwrap()
            .with_role("gm")
            .with_usage_sink(sink.clone());
        let req = harness::EpilogueRequest {
            goal_label: "救助と生還".into(),
            goal_narration: "救助の船が来た。".into(),
            instruction: "後日譚".into(),
            world: String::new(),
            protagonist: String::new(),
            synopsis: vec![],
            chronicle: vec![],
            last_narration: String::new(),
        };

        let text = super::write_epilogue(&gm, Some(sink), &req).await.expect("エピローグが返る");
        assert_eq!(text, "そして二人は島を出た。");
        assert_eq!(*seen.lock().unwrap(), vec!["epilogue".to_string()], "利用量ログの役割");
        let stat = gm.cache_stat();
        assert_eq!(stat.total_requests, 0, "GM の client の計器に数えない");
        assert_eq!(stat.last_prompt, 0, "コンテキストの使用率をエピローグの入力で上書きしない");
    }

    /// 【統合・opt-in】実書庫の一覧 API が RemoteList へ deserialize できる (DTO の契約確認)。
    /// 実行: cargo test --lib -- --ignored fetch_site_packages_deserializes
    #[tokio::test]
    #[ignore = "稼働中の書庫サーバ (localhost:4000) が要る"]
    async fn fetch_site_packages_deserializes_live_list() {
        let base = std::env::var("LOREKEEL_SITE_TEST_URL")
            .unwrap_or_else(|_| "http://localhost:4000".to_string());
        let list = super::fetch_site_packages(base, Some(1), None, None, Some("popular".into()))
            .await
            .expect("一覧が RemoteList へ deserialize できる");
        assert!(list.page >= 1 && list.page_size > 0, "ページネーション情報がある");
        // items が空でも契約違反ではない (dev の中身次第)。在れば必須フィールドが埋まっている。
        if let Some(p) = list.items.first() {
            assert!(!p.id.is_empty() && !p.title.is_empty());
        }
    }

    /// 【統合・opt-in】書庫 (実 dev サーバ or モック) から DL→検証→展開→manifest 読みの
    /// 全経路が通る。実行:
    ///   LOREKEEL_SITE_TEST_URL=<base> LOREKEEL_SITE_TEST_ID=<uuid> \
    ///     cargo test --lib -- --ignored install_from_site
    #[tokio::test]
    #[ignore = "稼働中の書庫サーバ (LOREKEEL_SITE_TEST_URL) が要る"]
    async fn install_from_site_end_to_end() {
        let base = std::env::var("LOREKEEL_SITE_TEST_URL")
            .unwrap_or_else(|_| "http://localhost:4000".to_string());
        let id = std::env::var("LOREKEEL_SITE_TEST_ID").expect("LOREKEEL_SITE_TEST_ID を設定");
        let data_dir = std::env::temp_dir().join(format!(
            "kataribe_site_e2e_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let installed = super::install_from_site(&base, &id, None, &data_dir)
            .await
            .expect("DL→検証→展開→manifest 読みが通る");
        assert!(
            Path::new(&installed.path).join("package.yaml").is_file(),
            "展開先に package.yaml がある"
        );
        assert!(!installed.title.is_empty(), "manifest の title が読めている");
        // spec 17 Phase A: 書庫取得物には出所メタが書かれ、tree_hash が現状と一致する
        // (install 直後 = 編集なし)。
        let meta = crate::update::read_source_meta(Path::new(&installed.path))
            .expect("出所メタが書かれている");
        assert!(!meta.content_hash.is_empty());
        assert_eq!(
            meta.tree_hash,
            crate::update::tree_hash(Path::new(&installed.path)).unwrap(),
            "install 直後の tree_hash は再計算と一致 (編集なし)"
        );
    }

    /// 【セーブスロット PoC (2026-07-16, spec 07 Phase D)】ファイル名は安定で、
    /// 5 スロットは互いに・オートセーブとも衝突しない (同フォルダ同居の前提)。
    #[test]
    fn save_file_names_are_stable_and_slots_distinct_from_autosave() {
        use super::{package_save_stem, save_file_name, SAVE_SLOTS};
        let stem = package_save_stem(Path::new(r"D:\pkgs\houkago"));
        assert_eq!(
            stem,
            package_save_stem(Path::new(r"D:\pkgs\houkago")),
            "同一パスは常に同じ stem (プロセス/バージョン非依存)"
        );
        assert_ne!(
            stem,
            package_save_stem(Path::new(r"D:\pkgs\escape")),
            "別パッケージは別 stem"
        );
        let auto = save_file_name(&stem, None);
        let slots: Vec<String> =
            (1..=SAVE_SLOTS).map(|n| save_file_name(&stem, Some(n))).collect();
        assert!(!slots.contains(&auto), "スロットはオートセーブと衝突しない");
        let uniq: std::collections::BTreeSet<&String> = slots.iter().collect();
        assert_eq!(uniq.len(), slots.len(), "{SAVE_SLOTS} スロットは互いに別ファイル");
        assert!(auto.ends_with(".yaml") && slots.iter().all(|s| s.ends_with(".yaml")));
    }

    /// 【セーブスロット PoC】一覧の語り冒頭 (snippet) は 60 字で切り (char 境界安全 =
    /// 日本語で panic しない)、literal `\n` も実改行も空白へ畳む (1 行表示)。
    #[test]
    fn narration_snippet_truncates_at_char_boundary_and_flattens_newlines() {
        use super::narration_snippet;
        let long = "あ".repeat(100);
        let s = narration_snippet(&long);
        assert_eq!(s.chars().count(), 61, "60 字 + …");
        assert!(s.ends_with('…'));
        assert_eq!(narration_snippet("一行目\\n二行目"), "一行目 二行目", "literal \\n は空白へ");
        assert_eq!(narration_snippet("一行目\n二行目"), "一行目 二行目", "実改行も空白へ");
        assert_eq!(narration_snippet("短い"), "短い", "短文はそのまま (… なし)");
    }

    /// 【マップ PoC (2026-07-16, spec 15)】可視範囲=霧: 訪問済み (a,b) とその1歩先 (c) だけ
    /// 出し、その先 (d) は霧で出さない。辺は visited ノードから出るものだけ (c→d は描かない)。
    #[test]
    fn map_view_shows_visited_and_one_hop_frontier_hiding_the_rest() {
        let sc = gm_core::Scenario::from_yaml(concat!(
            "title: t\nstart: a\n",
            "locations:\n",
            "  a: { description: d, items: {}, exits: [ { to: b } ] }\n",
            "  b: { description: d, items: {}, exits: [ { to: c } ] }\n",
            "  c: { description: d, items: {}, exits: [ { to: d } ] }\n",
            "  d: { description: d, items: {}, exits: [] }\n",
            "goal: { kind: always }\n"
        ))
        .unwrap();
        let mut s = sc.initial_state(1);
        s.location = "a".into();
        // 過去に b を通った記録 (現在地は a に戻っている)。
        let history =
            vec![harness::TurnLog { turn: 1, location: "b".into(), ..Default::default() }];
        let m = super::map_view(&sc, &s, &history);

        let ids: std::collections::BTreeSet<&str> =
            m.nodes.iter().map(|n| n.id.as_str()).collect();
        assert!(ids.contains("a") && ids.contains("b"), "訪問済み a,b は出る");
        assert!(ids.contains("c"), "1歩先 c は名前だけ出る (frontier)");
        assert!(!ids.contains("d"), "その先 d は霧 = 出さない");

        let a = m.nodes.iter().find(|n| n.id == "a").unwrap();
        assert!(a.current && a.visited, "a は現在地かつ訪問済み");
        let c = m.nodes.iter().find(|n| n.id == "c").unwrap();
        assert!(!c.visited && !c.current, "c は未踏 (frontier)");
        // 2026-09-09 ユーザー決定: 未踏でも**名前は出す** (リストで「行ける場所が在る」を示す)。
        // 伏せるのは中身 (説明・画像) だけ — 名前は道しるべ、説明はネタバレの重さが違う。
        assert_eq!(c.title, "c", "未踏でも名前は出す (title 空なら id へフォールバック)");
        assert!(
            c.description.is_empty() && c.image.is_none(),
            "未踏の中身 (説明・画像) は伏せたまま"
        );
        assert!(!a.title.is_empty() && a.description == "d", "訪問済みは名前と説明を持つ");

        // 辺は visited (a,b) から出るものだけ。c→d は描かない (c は frontier)。
        assert!(m.edges.iter().any(|e| e.from == "a" && e.to == "b"));
        assert!(m.edges.iter().any(|e| e.from == "b" && e.to == "c"));
        assert!(!m.edges.iter().any(|e| e.from == "c"), "frontier からの辺は描かない");
    }

    /// 【マップ PoC】gate 未達の出口は locked (🔒)、現在地は current。
    #[test]
    fn map_view_marks_locked_exits_and_current() {
        let sc = gm_core::Scenario::from_yaml(concat!(
            "title: t\nstart: a\n",
            "locations:\n",
            "  a: { description: d, items: {}, exits: [ { to: b, gate: { kind: flag_is, key: open, value: true } } ] }\n",
            "  b: { description: d, items: {}, exits: [] }\n",
            "goal: { kind: always }\n"
        ))
        .unwrap();
        let s = sc.initial_state(1); // 現在地 a、flag open は未設定 (=false)。
        let m = super::map_view(&sc, &s, &[]);

        let e = m.edges.iter().find(|e| e.from == "a" && e.to == "b").expect("a→b がある");
        assert!(e.locked, "gate (flag open=true) 未達なので locked (🔒)");
        assert!(m.nodes.iter().find(|n| n.id == "a").unwrap().current, "a が現在地");
    }

    /// 【思考の深さと出力上限 — 保存前の検め】不正値を .env に書くと `LlmConfig::from_env` が
    /// Config エラーになり、**設定できたのにゲームが始められない**という形で跳ね返る。
    /// 設定 UI から自分の首を絞められる経路を作らないための門番。語彙は llm_client の
    /// parser に委ねているので、あちらに値が増えればここも自動で通る (表を写さない)。
    #[test]
    fn llm_tuning_is_validated_before_it_reaches_the_env_file() {
        // 空 = 未設定 (env_opt が空を None に落とすので「送らない」を表せる)。
        assert!(super::validate_llm_tuning("", "").is_ok(), "両方とも未設定は通る");
        assert!(super::validate_llm_tuning("  ", " ").is_ok(), "空白だけも未設定");
        for ok in ["low", "medium", "high", "xhigh", "max", "HIGH", " x-high "] {
            assert!(super::validate_llm_tuning(ok, "").is_ok(), "{ok} は llm_client の語彙");
        }
        assert!(super::validate_llm_tuning("", "16000").is_ok(), "上限は正の整数");

        // 不正値は**書く前に**弾く。
        assert!(super::validate_llm_tuning("ultra", "").is_err(), "語彙に無い深さ");
        assert!(super::validate_llm_tuning("", "0").is_err(), "上限 0 は何も生成できない");
        assert!(super::validate_llm_tuning("", "-1").is_err(), "負の上限");
        assert!(super::validate_llm_tuning("", "16k").is_err(), "整数でない上限");

        // 文言は次の一手を含む (何が受理されるかを言う)。
        let msg = super::validate_llm_tuning("ultra", "").unwrap_err();
        assert!(msg.contains("low") && msg.contains("max"), "受理される語彙を名指す: {msg}");
    }

    /// 【failures #98 の一族 — 守りが人に届いていなかった】`LlmConfig::warnings` は spec 12
    /// Phase B から在るのに **production から一度も呼ばれておらず**、テストだけが触っていた。
    /// 設定 UI から effort を選べるようにする以上、「思考が本文を食い潰す」「effort と
    /// temperature の併用は 400」は保存した本人に届かなければ意味がない。
    #[test]
    fn effort_warnings_have_a_production_caller() {
        let src = include_str!("lib.rs");
        assert!(
            src.contains("c.warnings()"),
            "set_llm_config が LlmConfig::warnings を呼んで返すこと (呼ばなければ守りは誰にも届かない)"
        );
        // 警告そのものの中身は llm_client 側の PoC が固めている (ここは配線の表明)。
        let cfg = llm_client::LlmConfig::new("https://api.anthropic.com", "k", "claude-opus-5");
        assert!(cfg.warnings().is_empty(), "effort 未設定なら無音");
    }

    /// 【一度きりの持ち越しは受理されたときだけ入れ替える (2026-11-24)】発火で想起した伏線
    /// (memoria) と直前の判定の結果は、次の 1 ターンにだけ GM へ渡す。`do_play_turn` は run_turn の
    /// **前に**取り出して空にしていたので、その 1 ターンが却下 (全試行の失敗) か LLM の失敗で
    /// 終わると、どちらも二度と GM に届かなかった (直前の語りの 2026-09-13 と同じ形)。
    /// GameSession と AppHandle はテストで組めないので、ここは形の表明: 取り出さずに借用で渡し、
    /// 入れ替えるのは受理の腕の中だけ。
    #[test]
    fn one_turn_carryovers_survive_a_rejected_turn() {
        let src = include_str!("lib.rs");
        let start = src.find("async fn do_play_turn(").expect("do_play_turn がある");
        let body = &src[start..];
        let end = body[1..].find("\nasync fn ").map(|i| i + 1).unwrap_or(body.len());
        let body = &body[..end];
        let accepted = body.find("TurnOutcome::Accepted {").expect("受理の腕");
        let rejected = body.find("TurnOutcome::Rejected {").expect("却下の腕");
        assert!(accepted < rejected);
        let accepted_arm = &body[accepted..rejected];
        for name in ["pending_lore", "pending_checks"] {
            assert!(
                !body.contains(&format!("mem::take(&mut sess.{name})")),
                "{name} を run_turn の前に取り出すと、却下されたターンで失われる"
            );
            assert!(body.contains(&format!("&sess.{name},")), "{name} は借用で run_turn へ渡す");
            assert!(
                accepted_arm.contains(&format!("sess.{name} = ")),
                "{name} は受理されたターンで入れ替える (入れ替えないと前の値が積み残る)"
            );
        }
    }

    /// 【費用の上限の配線 (spec 38「費用の上限」、2026-12-01)】
    /// - `build_cancel` は待っている費用の確認にも「止める」を返す (返さないと、確認を待ったまま組み立てが
    ///   止まらず `BuildGuard` も降りない)。順は取り消しを立ててから返す (`SlotAsk` が待ちを開いてから
    ///   取り消しを見るのと対 — 逆だと、知らせの直前に押された取り消しを取りこぼす)
    /// - `build_run` は関門つきで組み立て、記録に上限を残す
    ///
    /// State と AppHandle はテストで組めないので、ここは形の表明 (受け口の振る舞いは build_job の PoC)。
    #[test]
    fn build_cancel_answers_a_waiting_budget_question_and_build_run_is_gated() {
        let src = include_str!("lib.rs");
        let body_of = |head: &str| {
            let start = src.find(head).unwrap_or_else(|| panic!("{head} がある"));
            let body = &src[start..];
            let end = body[1..].find("\n#[tauri::command]").map(|i| i + 1).unwrap_or(body.len());
            &body[..end]
        };
        let cancel = body_of("async fn build_cancel(");
        let store = cancel.find("cancel.0.store(true").expect("取り消しを立てる");
        let reply = cancel.find("reply.0.reply(false)").expect("待っている確認に「止める」を返す");
        assert!(store < reply, "取り消しを立ててから返す");
        let run = body_of("async fn build_run(");
        assert!(run.contains("TokenBudget::new("), "build_run は費用の上限を作る");
        assert!(run.contains("&cancel.0, &gate,"), "run_build に関門を渡す (Unmetered にしない)");
        assert!(run.matches("BudgetLog::of(&gate)").count() == 2, "記録の 2 経路とも上限を残す");
        // 受け口の状態と答えの command が登録されている (無いと実行時にだけ落ちる)。
        assert!(src.contains(".manage(BuildBudgetReply("), "受け口を manage する");
        let handler = &src[src.find("generate_handler![").expect("command の表")..];
        let handler = &handler[..handler.find("])").expect("表の終わり")];
        assert!(handler.contains("build_budget_reply,"), "build_budget_reply を登録する");
    }

    /// 【`..` 畳み】asset protocol が拒否する `..` をパスから除去する (403 の原因対策)。
    #[test]
    fn normalize_path_collapses_parent_dirs() {
        #[cfg(windows)]
        let p = Path::new(r"D:\Github\Kataribe\app\src-tauri\..\..\packages\houkago");
        #[cfg(windows)]
        let want = PathBuf::from(r"D:\Github\Kataribe\packages\houkago");
        #[cfg(not(windows))]
        let p = Path::new("/home/u/proj/app/src-tauri/../../packages/houkago");
        #[cfg(not(windows))]
        let want = PathBuf::from("/home/u/proj/packages/houkago");
        let got = normalize_path(p);
        assert_eq!(got, want, ".. が畳まれ '..' を含まない");
        assert!(!got.to_string_lossy().contains(".."), "結果に '..' が残らない");
    }

    /// 【failures #98 — 沈黙する失敗の配線】backend が `app.emit("...")` で出すゲーム
    /// イベントは、frontend の `GAME_EVENTS` (transport.ts の中継表) に**全部**載っていなければ
    /// ならない。載っていない名前は `LocalTransport.onEvent` が購読せず、ホストがゲストへ
    /// 中継もしないので、emit しても**誰にも届かず**エラーも出ない — `epilogue-failed` を
    /// 足すとき frontend を忘れると、この Red で分かる。名前の一覧は両ファイルの本文から
    /// 機械抽出する (手で写した一覧は写し漏れの側に穴を開ける)。
    #[test]
    fn every_emitted_game_event_is_forwarded_by_the_frontend_transport() {
        let backend = include_str!("lib.rs");
        let transport = include_str!("../../src/transport.ts");
        let mut emitted: Vec<&str> = backend
            .match_indices(".emit(\"")
            .map(|(i, m)| {
                let rest = &backend[i + m.len()..];
                &rest[..rest.find('"').expect("閉じ引用符")]
            })
            // イベント名の形 (英小文字とハイフン) だけ残す — このテスト自身の doc comment の
            // `.emit("...")` のような説明用の書き方を拾わない (本文は自分自身を include する)。
            .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
            .collect();
        emitted.sort_unstable();
        emitted.dedup();
        // 抽出器が実物を捉えていることの自己検査 (0 件で緑になる形を許さない)。
        assert!(emitted.contains(&"synopsis-failed"), "抽出できていない: {emitted:?}");
        let table_start = transport.find("export const GAME_EVENTS").expect("GAME_EVENTS がある");
        let table = &transport[table_start..];
        let table = &table[..table.find(']').expect("配列の閉じ")];
        for name in &emitted {
            assert!(
                table.contains(&format!("\"{name}\"")),
                "backend が emit する `{name}` が transport.ts の GAME_EVENTS に無い = 誰にも届かない"
            );
        }
    }

    /// 【failures #98 の棚卸し】非致命の失敗を eprintln だけで済ませていた 3 経路の返りに、
    /// 警告の欄が**常に**載る (None/空でも欄が在る = frontend の型がそのまま読める)。
    /// 出所メタが書けない (更新検知が無効になる) / 参照画像が合計上限で落ちた、は
    /// 「動くが期待した効果が出ない」形で沈黙するので、返りに載せて見せる。
    #[test]
    fn non_fatal_warnings_ride_on_the_result_dtos() {
        use super::{GeneratedImageView, InstalledPackage, UpdateResult};
        let v = serde_json::to_value(InstalledPackage {
            path: "p".into(),
            title: "t".into(),
            warning: None,
        })
        .unwrap();
        assert!(v.as_object().unwrap().contains_key("warning"));
        assert!(v["warning"].is_null());
        let v = serde_json::to_value(UpdateResult {
            title: "t".into(),
            from_version: None,
            to_version: None,
            warning: Some("出所メタを更新できませんでした".into()),
        })
        .unwrap();
        assert_eq!(v["warning"], "出所メタを更新できませんでした");
        let v = serde_json::to_value(GeneratedImageView {
            data_url: "data:".into(),
            prompt: "p".into(),
            mime: "image/png".into(),
            dropped_refs: vec!["ref3.webp".into()],
            history_warning: None,
        })
        .unwrap();
        assert_eq!(v["dropped_refs"], serde_json::json!(["ref3.webp"]));
        // spec 37: 履歴への書き込み失敗も欄として常に載る (null = 失敗なし)。
        assert!(v.as_object().unwrap().contains_key("history_warning"));
        assert!(v["history_warning"].is_null());
    }
}

