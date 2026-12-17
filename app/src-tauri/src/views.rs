//! frontend 向けの view DTO (状態の真実ではなく描画用のスナップショット) と、その組み立て。

use gm_core::{is_goal, GameState, ImageHold, Lang, Scenario, PLAYER};
use harness::{FiredBeat, TurnLog};
use llm_client::CacheStat;
use serde::Serialize;

use crate::map_view::MapView;
use crate::session::GameSession;

#[derive(Serialize)]
pub(crate) struct StatView {
    pub(crate) key: String,
    pub(crate) value: i64,
}

#[derive(Serialize)]
pub(crate) struct EntityView {
    pub(crate) id: String,
    pub(crate) stats: Vec<StatView>,
    /// 獲得済みの能力 (閉世界 capability)。ここに無い能力は存在しない。
    pub(crate) skills: Vec<String>,
    /// 所持物 (閉世界)。NPC は譲渡 (GiveItem) でのみ受け取る。
    pub(crate) items: Vec<String>,
    /// 文字列属性 (クラス/職業/種族 等。可変。トリガーで書き換わる)。
    pub(crate) attributes: Vec<StatStrView>,
    /// 設定・背景・性向 (authored の語り素材、CharacterDef.profile / Protagonist.profile)。
    /// プロフィールダイアログの本文。無ければ空。
    pub(crate) profile: String,
}

/// 文字列属性の 1 エントリ (key=value)。
#[derive(Serialize)]
pub(crate) struct StatStrView {
    pub(crate) key: String,
    pub(crate) value: String,
}

#[derive(Serialize)]
pub(crate) struct StateView {
    pub(crate) turn: u32,
    /// 現在地の LocationId (機械用セレクタ)。
    pub(crate) location: String,
    /// 現在地の表示名 (`Location.title`)。空なら frontend が id へフォールバック。
    pub(crate) location_title: String,
    pub(crate) inventory: Vec<String>,
    pub(crate) flags: Vec<FlagView>,
    pub(crate) entities: Vec<EntityView>,
    pub(crate) goal_reached: bool,
    /// このモジュールの名前付き goal (目標) の一覧 (authored 順)。
    /// プレイヤーに「何を目指せる盤面か」を示す (when/narration はネタバレゆえ出さない。
    /// hint は作者が意図的に開示する道しるべ)。単一 goal (無名・後方互換) のシナリオでは空。
    pub(crate) goals: Vec<GoalView>,
    /// 到達した goal の id (一覧のハイライト用)。未到達なら None。
    pub(crate) reached_goal: Option<String>,
    /// パーティのロスター (spec 23 (b)。作者宣言 `Scenario.party` = 人間が embody できる仲間)。
    /// 卓の席割りでゲストに割り当て可能な entity の候補。単騎/非 co-op では空。
    pub(crate) party: Vec<String>,
}

/// フラグ一覧の 1 エントリ。title は表示名 (flag_titles、空なら frontend が key へフォールバック)、
/// cause は「何をして立ったか」= flag_turns (真化ターン) を chronicle の該当ターン要約と join した文。
#[derive(Serialize)]
pub(crate) struct FlagView {
    pub(crate) key: String,
    pub(crate) title: String,
    /// 立ったターン (flag_turns)。無ければ None (旧セーブ等)。
    pub(crate) turn: Option<u32>,
    /// 立った経緯 (chronicle の該当ターン要約)。無ければ None。
    pub(crate) cause: Option<String>,
}

/// 目標一覧の 1 エントリ (id + 表示名 + プレイヤー向けヒント)。
#[derive(Serialize)]
pub(crate) struct GoalView {
    pub(crate) id: String,
    /// 人間向けの表示名 (id は機械用セレクタ)。空なら frontend が id へフォールバック。
    pub(crate) title: String,
    /// 「何をすればだいたい行けるか」の authored ヒント。空なら表示なし。
    pub(crate) hint: String,
}

#[derive(Serialize)]
pub(crate) struct RollView {
    pub(crate) sides: u32,
    pub(crate) dc: u32,
    pub(crate) result: u32,
    pub(crate) success: bool,
}

/// 技能判定の結果 view。
#[derive(Serialize)]
pub(crate) struct CheckView {
    pub(crate) entity: String,
    pub(crate) stat: String,
    pub(crate) sides: u32,
    /// ダイス個数 (既定 1)。roll は素の合計 (3D6×5 系、2026-07-20)。
    pub(crate) count: u32,
    /// 出目の乗数 (既定 1)。total = 合計×times+修正。
    pub(crate) times: i64,
    pub(crate) roll: u32,
    pub(crate) modifier: i64,
    pub(crate) total: i64,
    pub(crate) dc: u32,
    pub(crate) success: bool,
    /// authored challenge の結末ナレーション (毎回・同ターン)。無ければ空。
    pub(crate) narration: String,
    /// authored challenge の結末効果音の**アセット ID** (scenario の欄の値そのまま。解決は各クライアントが
    /// `resolve_asset_path` で行う = spec 23 Phase A → one-shot 再生)。無ければ None。
    pub(crate) sound: Option<String>,
    /// d100 ロールアンダー判定の成功度 (spec 16)。critical/extreme/hard/regular/failure/fumble
    /// の機械 id (表示は frontend の言語表)。加算式判定は None。
    pub(crate) degree: Option<String>,
    /// spec 18 Phase B: プッシュ (振り直し) を経て確定した判定か。
    pub(crate) pushed: bool,
    /// spec 18 Phase B: 差分買いで支払った量 (0 = 買っていない)。
    pub(crate) spent: i64,
    /// spec 18 Phase B: 決断待ちで凍結中か (帰結未適用・結末文なし。決断 UI が続く)。
    pub(crate) pending: bool,
}

/// 差分買いの 1 段 (決断 UI のボタン素材。spec 18 Phase B)。
#[derive(Serialize)]
pub(crate) struct BuyOptionView {
    /// 買い上げ先: percentile = regular/hard/extreme、additive = success。
    pub(crate) degree: String,
    pub(crate) cost: i64,
    /// 支払い元 stat (表示用)。
    pub(crate) from: String,
    /// 支払い後の残量 (表示用 —「残 41」)。
    pub(crate) remaining: i64,
}

/// 決断待ちの判定と選択肢 (spec 18 Phase B)。TurnView/GameView に載り、frontend が
/// 開帳後に決断パネルを出す。決断が確定するまで次のターンは回せない。
#[derive(Serialize)]
pub(crate) struct DecisionView {
    pub(crate) challenge: String,
    pub(crate) entity: String,
    pub(crate) stat: String,
    pub(crate) can_push: bool,
    /// プッシュの代償 (stat, 量)。無償なら None。
    pub(crate) push_cost_from: Option<String>,
    pub(crate) push_cost_amount: Option<i64>,
    pub(crate) buys: Vec<BuyOptionView>,
}

/// 進行中の対決の view (spec 18 Phase C)。frontend の ContestPanel の素。
#[derive(Serialize)]
pub(crate) struct ContestView {
    pub(crate) contest: String,
    pub(crate) description: String,
    pub(crate) opponent: String,
    /// 相手の表示名 (CharacterDef.name。無ければ id)。
    pub(crate) opponent_name: String,
    pub(crate) rounds: u32,
    pub(crate) wins: u32,
    pub(crate) losses: u32,
    pub(crate) ties: u32,
}

pub(crate) fn contest_view(state: &GameState, scenario: &Scenario) -> Option<ContestView> {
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
pub(crate) fn decision_view(state: &GameState, scenario: &Scenario) -> Option<DecisionView> {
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
pub(crate) struct StatRollView {
    pub(crate) entity: String,
    pub(crate) key: String,
    pub(crate) count: u32,
    pub(crate) sides: u32,
    pub(crate) bonus: i64,
    pub(crate) rolls: Vec<u32>,
    pub(crate) amount: i64,
}

/// 発火した反応ビート + recall された伏線。伏線は役割 (spec 41、memoria の `mode`) で 2 つに分けて運ぶ。
#[derive(Serialize)]
pub(crate) struct BeatView {
    pub(crate) narration: String,
    /// プレイヤーに見せる場面 (`mode: scene`)。会話ログはビートと同じく展開して出す。
    pub(crate) scenes: Vec<String>,
    /// GM にだけ渡す背景 (`mode: hint`。次のターンに GM が織り込む)。会話ログは ◈ に畳む。
    pub(crate) recalled: Vec<String>,
    /// 発火時のイベント CG の**アセット ID** (解決は各クライアントが `resolve_asset_path`)。無ければ None。
    pub(crate) image: Option<String>,
    /// イベント CG の表示モード ("background" | "overlay")。未指定なら None (=background 扱い)。
    pub(crate) image_mode: Option<String>,
    /// イベント CG の保持 ("show" = 消すまで / "hide" = 消す)。省略はそのターンだけ (従来)。
    pub(crate) image_hold: Option<String>,
    /// 発火時の SE の**アセット ID** (解決は各クライアントが `resolve_asset_path` → one-shot 再生)。無ければ None。
    pub(crate) sound: Option<String>,
}

/// あらすじ 1 章の view (spec 10)。リスト key は upto_turn (title は表示専用)。
#[derive(Serialize, Clone)]
pub(crate) struct SynopsisView {
    pub(crate) upto_turn: u32,
    pub(crate) title: String,
    pub(crate) text: String,
}

/// 「最近の出来事」の 1 行 (未圧縮 chronicle の要約。あらすじタブの下段)。
#[derive(Serialize, Clone)]
pub(crate) struct LogLineView {
    pub(crate) turn: u32,
    pub(crate) summary: String,
}

pub(crate) fn synopsis_view(e: &harness::SynopsisEntry) -> SynopsisView {
    SynopsisView { upto_turn: e.upto_turn, title: e.title.clone(), text: normalize(&e.text) }
}
pub(crate) fn log_line_view(l: &TurnLog) -> LogLineView {
    LogLineView { turn: l.turn, summary: normalize(&l.summary) }
}

/// 開幕 view (new_game の戻り)。
#[derive(Serialize)]
pub(crate) struct GameView {
    pub(crate) title: String,
    pub(crate) location: String,
    pub(crate) description: String,
    pub(crate) state: StateView,
    /// 背景画像の**アセット ID** (持続中のイベント CG があればそれ、無ければ現在地の背景。
    /// 解決は各クライアントが `resolve_asset_path`)。無ければ None。
    pub(crate) background: Option<String>,
    /// 現在地のループ BGM の**アセット ID** (解決は各クライアントが `resolve_asset_path` → <audio loop>)。無ければ None。
    pub(crate) bgm: Option<String>,
    /// 現在地に居る NPC (顔アイコン行)。
    pub(crate) present_characters: Vec<CharacterView>,
    /// 登場人物の一覧 (spec 35 Phase D のキャラ別の声の割り当て UI の素)。
    pub(crate) cast: Vec<CharacterView>,
    /// オートセーブから再開したときの再開情報 (spec 07 Phase C)。新規開始なら None。
    pub(crate) resumed: Option<ResumeView>,
    /// scenario の lint (非 fatal な作者向け警告。死んだ flag_hint 等)。開幕ログに ⚠ で出す。
    pub(crate) warnings: Vec<String>,
    /// あらすじ全量 (spec 10)。新規開始は空、再開はセーブから復元。以後は TurnView の差分で伸びる。
    pub(crate) synopsis: Vec<SynopsisView>,
    /// 「最近の出来事」= 未圧縮 chronicle の 1 行要約列 (再開時の初期表示。以後は差分で伸びる)。
    pub(crate) recent_log: Vec<LogLineView>,
    /// マップ (spec 15) — 訪問済み+1歩先の有向グラフ。
    pub(crate) map: MapView,
    /// 決断待ちの判定 (spec 18 Phase B)。再開時にセーブから復元される (決断はセーブを跨いで生きる)。
    pub(crate) decision: Option<DecisionView>,
    /// 進行中の対決 (spec 18 Phase C)。再開時にセーブから復元される。
    pub(crate) contest: Option<ContestView>,
    /// 既成事実全量 (spec 20)。新規開始は空、再開はセーブから復元。
    pub(crate) facts: Vec<FactView>,
    /// 既成事実のユーザー権限 (spec 20): "open" | "locked"。frontend は locked でタブごと隠す。
    pub(crate) facts_policy: String,
}

/// [`gm_core::FactsPolicy`] を frontend 向けの文字列へ。
pub(crate) fn facts_policy_str(p: gm_core::FactsPolicy) -> String {
    match p {
        gm_core::FactsPolicy::Open => "open",
        gm_core::FactsPolicy::Locked => "locked",
    }
    .to_string()
}

/// 既成事実の 1 行 (spec 20)。frontend の既成事実タブと 📝 ログ行の素材。
#[derive(Serialize, Clone)]
pub(crate) struct FactView {
    pub(crate) id: u64,
    /// "gm" | "user" (UI バッジ)。
    pub(crate) origin: String,
    pub(crate) text: String,
    pub(crate) turn: u32,
    pub(crate) score: u32,
}

pub(crate) fn fact_views(list: &[harness::FactEntry]) -> Vec<FactView> {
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
pub(crate) fn scenario_warnings(scenario: &Scenario) -> Vec<String> {
    harness::scenario_lint_messages(scenario)
}

/// セーブから再開したときに frontend が開幕ログへ出す情報。
#[derive(Serialize)]
pub(crate) struct ResumeView {
    /// 再開時点のターン数。
    pub(crate) turn: u32,
    /// 前回までの語り (継続文脈のスナップショット。ログに「前回のあらすじ」として出す)。
    pub(crate) last_narration: String,
    /// 版不一致などの警告 (拒否はしない — content の軽微な修正でセーブを殺さない)。
    pub(crate) warnings: Vec<String>,
    /// 終幕後のセーブなら生成済みのエピローグ (spec 11、2026-09-19)。「前回までの語り」の後に出す。
    pub(crate) epilogue: Option<String>,
}

/// 1 ターンの結果 view (play_turn の戻り)。
#[derive(Serialize)]
pub(crate) struct TurnView {
    /// 受理されたか (false なら却下されつづけた)。
    pub(crate) accepted: bool,
    /// 表示用の平らな語り (spec 35 の `plain`)。ログ書き出し・読み上げ (Phase D まで) が読む。
    pub(crate) narration: String,
    /// 話者を解決した段 (spec 35 Phase C)。frontend は空でなければ吹き出しで描く。却下ターンは空。
    pub(crate) segments: Vec<SegmentView>,
    pub(crate) rolls: Vec<RollView>,
    pub(crate) checks: Vec<CheckView>,
    /// 可変量ダイス (roll_stat) の監査記録 (spec 16)。
    pub(crate) stat_rolls: Vec<StatRollView>,
    pub(crate) beats: Vec<BeatView>,
    pub(crate) attempts: u32,
    /// 却下時の理由 (session.lang で localize 済み)。
    pub(crate) reasons: Vec<String>,
    /// 受理されたが、それまでに却下された各試行の理由 (試行順・localize 済み)。空なら一発合格。
    /// 「なぜ筋を通すのに N 回かかったか」を author に見せる (Grok 等で却下が多い時の診断)。
    pub(crate) retries: Vec<Vec<String>>,
    pub(crate) state: StateView,
    pub(crate) goal_reached: bool,
    /// 到達した名前付き goal の id (複数 goal のどれに達したか)。単一 goal/未到達なら None。
    pub(crate) goal_id: Option<String>,
    /// 到達 goal の表示名 (authored title)。空/未到達なら None (frontend は id へフォールバック)。
    pub(crate) goal_title: Option<String>,
    /// 到達 goal の結末ナレーション (authored)。空/未到達なら None。
    pub(crate) goal_narration: Option<String>,
    /// 背景画像の**アセット ID** (持続中のイベント CG があればそれ、無ければ現在地の背景。
    /// 解決は各クライアントが `resolve_asset_path`)。無ければ None。
    pub(crate) background: Option<String>,
    /// 現在地のループ BGM の**アセット ID** (解決は各クライアントが `resolve_asset_path` → <audio loop>)。無ければ None。
    pub(crate) bgm: Option<String>,
    /// 現在地に居る NPC (顔アイコン行)。
    pub(crate) present_characters: Vec<CharacterView>,
    /// campaign で次モジュールへ遷移したとき、遷移先モジュールの開幕情報。単発/未遷移なら None。
    /// このとき state/background/present_characters は**遷移先**を指す (goal_* は遷移元の結末)。
    pub(crate) transition: Option<TransitionView>,
    /// プロンプトキャッシュの健全性 (このセッションの累計)。frontend が連続 miss を検知して
    /// 「キャッシュ経路が壊れているかも」を警告する (#44/#45 — 漏出は usage が一次ソース)。
    pub(crate) cache: CacheStat,
    /// このターンで確定したあらすじ章の**追記差分** (spec 10)。append-only ゆえ frontend は
    /// push するだけ。通常 0〜1 件 (凍結リトライの強制消化と遷移圧縮が重なると 2 件)。
    pub(crate) new_synopsis: Vec<SynopsisView>,
    /// このターンで chronicle に積まれた行の差分 (「最近の出来事」用。通常 1 件、遷移ターンは
    /// 章替わりマーカー込みで 2 件、却下ターンは 0 件)。
    pub(crate) new_log: Vec<LogLineView>,
    /// エピローグ本文 (spec 11)。到達 goal に epilogue_prompt があり終端 (遷移しない) の
    /// 受理ターンだけ Some。生成失敗時は None (結末文 + バナーの従来表示 = フォールバック)。
    pub(crate) epilogue: Option<String>,
    /// 既成事実 (spec 20): 全量スナップショット。**GM は書かない**ので、ターン処理では
    /// 常に None (変えるのはユーザー編集コマンドだけ)。将来ターン中に変わる経路が
    /// 生えたときのために Option のまま残す。
    pub(crate) facts: Option<Vec<FactView>>,
    /// 既成事実のユーザー権限 (spec 20 Phase E)。campaign 遷移で盤面が変われば追従する。
    pub(crate) facts_policy: String,
    /// マップ (spec 15) — 訪問済み+1歩先の有向グラフ。移動/遷移で変わるので毎ターン返す
    /// (却下ターンは state 不変ゆえ現状スナップショット)。
    pub(crate) map: MapView,
    /// 決断待ちの判定 (spec 18 Phase B)。Some の間、frontend は開帳後に決断パネルを出し、
    /// resolve_dice_decision が確定するまで入力を締める。
    pub(crate) decision: Option<DecisionView>,
    /// 進行中の対決 (spec 18 Phase C)。Some の間、frontend は ⚔ パネルを出し入力を締める。
    pub(crate) contest: Option<ContestView>,
    /// 語りの事後検査 (spec 32 Phase A)。**開発者モードかつ Jev の鍵が在るときだけ** Some。
    /// Phase A は観測だけ — 却下もしないし GM へ還流もしない。
    pub(crate) consistency: Option<ConsistencyView>,
    /// 即興の設定の台帳 (spec 42 Phase A)。**開発者モードのときだけ** Some。観測だけ。
    pub(crate) claims: Option<crate::commands::claims::ClaimsTurnView>,
}

/// 語りの一貫性検査の結果 (spec 32 Phase A)。
#[derive(Serialize)]
pub(crate) struct ConsistencyView {
    /// スコアの高い順。閾値を超えなかった軸も**全部載せる** — Phase A の目的は
    /// ベースライン (発生率と分布) の測定なので、閾値以下こそ見たい。
    pub(crate) findings: Vec<ConsistencyFindingView>,
    /// 判定に使ったモデル版 (例 `jev-1.13.0`)。
    pub(crate) model: String,
}

/// 1 軸の判定。
#[derive(Serialize)]
pub(crate) struct ConsistencyFindingView {
    /// 人が読む軸名 (「不在者の発話」等)。
    pub(crate) axis: String,
    /// 機械可読な質問 id (秘匿は `secret:{entity}`)。
    pub(crate) question_id: String,
    pub(crate) score: f64,
    /// 閾値を超えたか。**Phase A では印であって却下条件ではない。**
    pub(crate) flagged: bool,
    /// 還流に乗せてよいか。秘匿は false (示唆でも漏れるので二値で切れない)。
    pub(crate) advisory: bool,
}

/// campaign のモジュール遷移 (前モジュールの goal 到達 → 次モジュールへ state を糸通しして差し替え)。
#[derive(Serialize)]
pub(crate) struct TransitionView {
    /// 遷移先モジュールのタイトル。
    pub(crate) module_title: String,
    /// 遷移先の開始ロケーション id。
    pub(crate) location: String,
    /// 遷移先の開幕描写。
    pub(crate) description: String,
}

/// 現在地の背景画像の**アセット ID** (spec 23 Phase A: DTO は絶対パスでなく ID を運ぶ)。
/// gm_core の不透明 ID をそのまま通す。解決は各クライアントが `resolve_asset_path`
/// command + convertFileSrc で行う (ゲストは自分のローカルパッケージで解決する契約)。
pub(crate) fn background_for(scenario: &Scenario, state: &GameState) -> Option<String> {
    scenario.location(&state.location)?.image.clone()
}

/// **実効背景** = 持続中のイベント CG があればそれ、無ければ現在地の背景 (2026-07-28)。
///
/// 瞬間 CG (`image_hold` 省略) は提示層が発火ターンだけ被せる派生値なのでここには来ない —
/// ここが返すのは「次のターンにも残っているべき背景」。
pub(crate) fn effective_background(sess: &GameSession) -> Option<String> {
    sess.sustained_cg
        .clone()
        .or_else(|| background_for(&sess.scenario, &sess.state))
}

/// 発火ビート列を順に畳んで、持続 CG の次の値を決める (**純粋**・PoC 対象)。
///
/// `show` = その CG を出したまま保持 / `hide` = 消す。`hide` に `image` が併記されていれば
/// **表示中のものと一致するときだけ**消す (別の CG に差し替わった後の取り消しが暴発しない)。
/// authored 順に畳むので、同じ settle で show→hide と書けば最後が勝つ (決定論)。
pub(crate) fn resolve_sustained_cg(current: Option<String>, beats: &[FiredBeat]) -> Option<String> {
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
pub(crate) fn bgm_for(scenario: &Scenario, state: &GameState) -> Option<String> {
    scenario.location(&state.location)?.bgm.clone()
}

/// 顔アイコン行の 1 キャラ。`icon` はアセット ID (無ければ None → frontend が initials)。
#[derive(Serialize)]
pub(crate) struct CharacterView {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) icon: Option<String>,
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
pub(crate) struct SegmentView {
    pub(crate) speaker: Option<String>,
    pub(crate) name: String,
    pub(crate) icon: Option<String>,
    pub(crate) text: String,
}

pub(crate) fn segment_views(scenario: &Scenario, segments: &[gm_core::ResolvedSegment], lang: Lang) -> Vec<SegmentView> {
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
pub(crate) fn cast_view(scenario: &Scenario) -> Vec<CharacterView> {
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
pub(crate) fn present_characters(scenario: &Scenario, state: &GameState) -> Vec<CharacterView> {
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
pub(crate) fn goal_view(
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

/// narration の literal `\n` を実改行へ正規化する (failures #16。提示層の責務、正本は触らない)。
pub(crate) fn normalize(s: &str) -> String {
    s.replace("\\n", "\n")
}

/// 発火ビート 1 件の view (ターン・決断・対決の 3 経路で共有)。伏線は役割で振り分ける (spec 41):
/// 場面 (`mode: scene`) は `scenes`、GM にだけ渡す背景 (`mode: hint`) は `recalled`。
pub(crate) fn beat_view(b: &FiredBeat) -> BeatView {
    BeatView {
        narration: normalize(&b.narration),
        scenes: b.scenes().iter().map(|t| normalize(t)).collect(),
        recalled: b.hints().iter().map(|f| normalize(&f.text)).collect(),
        // spec 23 Phase A: アセット ID をそのまま運ぶ (解決は各クライアント)。
        image: b.image.clone(),
        image_mode: b.image_mode.map(|m| match m {
            gm_core::ImageMode::Background => "background".to_string(),
            gm_core::ImageMode::Overlay => "overlay".to_string(),
        }),
        image_hold: b.image_hold.map(|h| match h {
            ImageHold::Show => "show".to_string(),
            ImageHold::Hide => "hide".to_string(),
        }),
        sound: b.sound.clone(),
    }
}

/// `viewer` = この view を見るプレイヤーの操作 entity (spec 23 Phase B で宛先別化)。
/// 単騎は常に主人公。多人数では participants の peer_id→entity_id で解決し、
/// **secret 属性は viewer 本人の分だけ通す** (spec 06 の「本人」を引数化しただけ —
/// フィルタは DTO 段階 = ネットに乗る前に落とす。frontend で隠すのは秘匿ではない)。
pub(crate) fn state_view(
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

#[cfg(test)]
mod tests {
    /// 【spec 41 伏線の振り分け】プレイヤーに見せる場面 (`mode: scene`) は `scenes` で運び (会話ログで
    /// 展開して出す)、GM にだけ渡す背景 (`mode: hint`) は従来の `recalled` (◈ に畳む)。
    /// 旧形は全部を `recalled` に入れていたので、見せたい場面も畳まれ、GM には「織り込め」と渡っていた。
    #[test]
    fn beat_view_splits_scenes_from_hints() {
        use super::*;
        use harness::{LoreMode, MemoryFragment};
        let frag = |text: &str, mode| MemoryFragment { id: "x".into(), tags: vec![], text: text.into(), mode };
        let b = FiredBeat {
            id: "ruka_astro".into(),
            narration: "るか「…」".into(),
            recalled: vec![frag("——昔から、そうだった。\\n今日、ありがと", LoreMode::Scene), frag("背景", LoreMode::Hint)],
            image: None,
            image_mode: None,
            image_hold: Some(gm_core::ImageHold::Show),
            sound: Some("se.ogg".into()),
        };
        let v = beat_view(&b);
        assert_eq!(v.narration, "るか「…」");
        assert_eq!(v.scenes, vec!["——昔から、そうだった。\n今日、ありがと".to_string()], "場面は scenes (literal \\n は改行へ)");
        assert_eq!(v.recalled, vec!["背景".to_string()], "背景だけが recalled");
        assert_eq!(v.image_hold.as_deref(), Some("show"));
        assert_eq!(v.sound.as_deref(), Some("se.ogg"));
    }

    /// 【spec 41 経路】ターン・決断・対決のどの経路でも、次のターンの `pending_lore` (GM への「織り込め」)
    /// に積むのは hint だけで、scene は継続文脈と経緯ログへ回す。GameSession はテストで組めないので形の表明。
    #[test]
    fn fired_lore_is_routed_by_mode_on_every_path() {
        for (name, src) in [
            ("play.rs", include_str!("commands/play.rs")),
            ("dice.rs", include_str!("commands/dice.rs")),
        ] {
            let body = &src[..src.find("#[cfg(test)]").unwrap_or(src.len())];
            assert!(
                !body.contains("b.recalled.clone()") && !body.contains("flat_map(|b| b.recalled)"),
                "{name}: 伏線を役割を見ずに pending_lore へ積んでいる"
            );
            assert!(body.contains("hint_fragments(&resolved)"), "{name}: hint だけを pending_lore へ");
            assert!(body.contains("scene_texts(&resolved)"), "{name}: scene を見せた側の経路へ");
            assert!(!body.contains("BeatView {"), "{name}: BeatView は beat_view で組む (振り分けを 1 か所に)");
        }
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
}
