//! session — backend が握る可変の真実 (GameSession) と、manage する共有状態の型。
//! sled のような排他資源ではないので manage してよい。

use std::path::PathBuf;

use gm_core::{CheckOutcome, GameState, Lang, Scenario};
use harness::{
    Campaign, CampaignMemory, LoreStore, MemoryFragment, ModuleId, PackageManifest, Synopsis,
    TurnLog,
};
use llm_client::LlmClient;
use tokio::sync::Mutex;

use crate::commands::party::{Participant, RevealView};

impl GameSession {
    /// 直前 1 ターンの**表示用**の語り (挿絵のプロンプト書き・エピローグ・セーブの `last_narration` が読む)。
    /// spec 35: `recent_narrations` は GM へ還流する書式 (台詞に id つき) なので、表示用は別に持つ。
    pub(crate) fn last_narration(&self) -> &str {
        &self.last_display
    }

    /// 直前の語りに決断・対決の結末を継ぎ足す (GM 向けと表示用の両方)。`scenes` はプレイヤーに
    /// 見せた伏線の場面 (spec 41、memoria の `mode: scene`)。
    pub(crate) fn extend_last_narration(&mut self, beats: &[String], scenes: &[String], checks: &[CheckOutcome]) {
        harness::extend_last_narration(&mut self.recent_narrations, beats, scenes, checks);
        let mut shown = vec![std::mem::take(&mut self.last_display)];
        harness::extend_last_narration(&mut shown, beats, scenes, checks);
        self.last_display = shown.pop().unwrap_or_default();
    }
}

pub(crate) struct GameSession {
    /// このプレイスルーの識別子 (spec 32)。**`turn` は新規ゲームでリセットされる**ので、
    /// consistency.jsonl を後から読むとき `turn` だけでは別セッションの行が混ざる
    /// (2026-09-21 の実データで 43 行が 4 セッション混在だった = 分母が数えられない)。
    /// 開始時刻の unix ミリ秒。セーブには入れない (再開のたびに新しい観測とみなす)。
    pub(crate) session_id: String,
    pub(crate) state: GameState,
    pub(crate) scenario: Scenario,
    pub(crate) lore: LoreStore,
    pub(crate) client: LlmClient,
    /// 直前ターンの発火で recall された伏線。次ターンの語りに注入する (memoria_bridge)。
    pub(crate) pending_lore: Vec<MemoryFragment>,
    /// 直前ターンの技能判定の結果。次ターンの語りに還流する。
    pub(crate) pending_checks: Vec<CheckOutcome>,
    /// 直前 K ターンの語り (古い順・末尾が直前)。次ターンに「続く情景」として渡し、既出描写の
    /// 繰り返しを防ぐ (継続性)。K は設定 (`LOREKEEL_RECENT_TURNS`、2026-09-13)。
    pub(crate) recent_narrations: Vec<String>,
    /// 直前 1 ターンの表示用の語り (spec 35 の `plain` + ビート)。セーブの `last_narration`。
    pub(crate) last_display: String,
    /// 経緯ログ (chronicle)。GM の summary を蓄積し「これまでの経緯」として還流する (中期記憶)。
    pub(crate) history: Vec<TurnLog>,
    pub(crate) lang: Lang,
    /// パッケージのフォルダ (アセット解決の起点)。`images/{id}` 等をここから解決する。
    pub(crate) package_root: PathBuf,
    /// campaign-entry パッケージなら地図 (モジュール接続トポロジ)。単発シナリオなら None。
    pub(crate) campaign: Option<Campaign>,
    /// 現在のモジュール id (campaign 時のみ意味を持つ)。advance の `from`。
    pub(crate) current_module: ModuleId,
    /// campaign の場所フラグ記憶 (spec 02)。再訪したモジュールで persistent フラグを復元する。
    pub(crate) campaign_memory: CampaignMemory,
    /// package manifest (campaign 前進で遷移先モジュールへ player/globals/world を継承させるのに要る)。
    pub(crate) manifest: PackageManifest,
    /// オートセーブの書き先 (app data dir。解決不能なら None = セーブ無効で続行)。spec 07 Phase C。
    pub(crate) save_path: Option<PathBuf>,
    /// 起動時に指定されたパッケージパス (SessionSave.content に刻む再ロード参照)。
    pub(crate) package_path: String,
    /// あらすじ (spec 10)。圧縮済み章 + 遷移契機の凍結リトライ範囲。セーブ対象。
    pub(crate) synopsis: Synopsis,
    /// 持続中のイベント CG (画像 ID)。`image_hold: show` で立ち `hide` で消える (2026-07-28)。
    /// 提示層の状態だが、セーブしないと再開で背景だけ巻き戻るのでセーブ対象。
    pub(crate) sustained_cg: Option<String>,
    /// 生成済みのエピローグ (spec 11、2026-09-19 からセーブ対象)。終幕のターンで生成に
    /// 成功したときだけ埋まり、再開・スロットのロードで読み返せる。GM には還流しない。
    pub(crate) epilogue: Option<String>,
    /// あらすじ要約用の専用 client (SUMMARY_LLM_*)。None なら GM の client を共用。
    pub(crate) summarizer: Option<LlmClient>,
    /// 既成事実 (spec 20)。正本の外の覚え書き。セーブ対象、campaign 遷移でも持ち越す。
    pub(crate) facts: Vec<harness::FactEntry>,
    /// 即興の設定の台帳 (spec 42)。開発者モードの受理ターンで抽出して増える。セーブ対象、
    /// campaign 遷移でも持ち越す (既成事実と同じ)。
    pub(crate) claims: harness::claims::ClaimLedger,
    /// 卓の参加者 (spec 23 Phase B)。空 = 単騎 (従来どおり)。**セッション中は不変・
    /// セーブ非対象** (卓は揮発 — 再開時はホストが join フローで張り直す。契約 participants)。
    pub(crate) participants: Vec<Participant>,
    /// ホスト自身の peer_id (participants の 1 行)。ホストの画面に出す view の viewer 解決に
    /// 使う。ホスト=player 固定 (2026-07-24 決定 3 改訂) ゆえ実効的に viewer は常に主人公だが、
    /// 解決経路は host_peer→entity の一般形のまま (単騎の None も主人公に落ちる)。
    pub(crate) host_peer: Option<String>,
    /// 入力窓 (spec 23 決定 4)。peer_id → 提出済みの行動文。締切 (三系統ともホスト frontend が
    /// 判断) で play_party_turn が束ねて消費する。未提出者は「黙っている」で合成される。
    pub(crate) pending_inputs: std::collections::BTreeMap<String, String>,
    /// ダイス開帳の順序カウンタ (spec 23 Phase B で spec 18 の frontend ローカル状態から昇格)。
    /// ホストが順序づけの正 — 単騎でも同じ経路 (reveal_next command) を通す。
    pub(crate) reveal: RevealView,
    /// spec 24: 場面の世代。新しいゲーム / ロード / campaign 遷移で進む。画像生成は非同期
    /// (OpenAI high で 60〜90 秒・ComfyUI は分単位) なので、発行時の世代を持って走り、
    /// 完了時に一致しなければ**古い場面の絵を新場面に敷かず破棄**する (契約 volatility)。
    pub(crate) scene_seq: u64,
    /// spec 24: 直近に生成した挿絵の原本 (mime, bytes)。保存 command がこれを書く (frontend から
    /// 1MB を送り返さない)。1 枚分だけ・差し替えで捨てる・セーブには入れない (揮発)。
    pub(crate) last_image: Option<(String, Vec<u8>)>,
}

/// spec 24: 場面世代の発番 (プロセス内で単調)。GameSession の構築と campaign 遷移で進める。
pub(crate) fn next_scene_seq() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(1);
    SEQ.fetch_add(1, Ordering::Relaxed)
}

/// new_game 前は None。
pub(crate) type SharedSession = Mutex<Option<GameSession>>;

/// ゲスト参加時のアセット解決 root (spec 23)。正本はホスト側 — ゲストの backend は
/// これだけを持つ (session と別に manage する = 遊休 backend の唯一の状態)。
pub(crate) type GuestAssetRoot = Mutex<Option<PathBuf>>;
