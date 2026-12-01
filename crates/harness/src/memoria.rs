//! Memoria 脚 (memoria_bridge)。トリガー発火点で**伏線・キャラ性格を semantic recall** し、
//! 語りに注入する。三権分立の「Memoria が覚える」脚。
//!
//! # 北極星の不変条件 (可変世界状態は禁忌)
//!
//! Memoria が持てるのは **不変の authored lore** ([`MemoryFragment`]: 伏線・性格) **だけ**。
//! HP・所持品・フラグ・位置・数値といった**可変世界状態は絶対に持たない** — それらは正本
//! ([`gm_core`]) の専有。可変状態を曖昧な recall に置くと「忘れる GM」を再現するため。
//! この不変条件は**型で構造的に保証**される: [`MemoryFragment`] は state フィールドを持てず、
//! [`Memoria::recall`] は `&self` (retrieval only、state を変えない)。
//!
//! # 依存性逆転 ([`DeltaProposer`](crate::DeltaProposer) と同型)
//!
//! [`Memoria`] trait に対して書く。実装 [`LoreStore`] は **文字 bigram TF-IDF の cosine 類似**で
//! semantic recall する (日本語は単語境界が無いため文字 n-gram が頑健、依存ゼロ・決定論・テスト可能)。
//! authored cue の exact id/tag 一致は意味類似に依らず常に最上位で保証する (旧 exact 挙動の上位互換)。
//! 神経 embedding 版が要れば同 trait 裏で差し替え可 (`ScriptedProposer` → `LlmClient` と同じ swap)。
//! `()` は「recall しない」null 実装。

use std::collections::HashMap;
use std::path::Path;

use gm_core::{FiredTrigger, ImageHold, ImageMode, TriggerId};
use serde::{Deserialize, Serialize};

use crate::error::HarnessError;

/// 不変の authored lore 断片 (伏線・キャラ性格)。**可変世界状態は持てない** —
/// フィールドは `id`(recall キー) / `tags`(別名キー) / `text`(本文) / `mode`(本文の役割) のみ。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryFragment {
    /// recall の主キー。`memoria/*.yaml` のファイル名 (拡張子なし)。loader が充填する。
    #[serde(default)]
    pub id: String,
    /// recall の別名キー (semantic surface)。cue がこのいずれかに一致すれば hit。
    #[serde(default)]
    pub tags: Vec<String>,
    /// 伏線/性格の本文。`mode` が hint なら GM が語りに織り込む素材、scene ならプレイヤーに見せる場面。
    pub text: String,
    /// 本文の役割 (spec 41)。省略 = hint (GM にだけ渡す背景)。scene = 発火時にプレイヤーへそのまま見せる場面で、GM は読まれた前提で続きを語る。
    #[serde(default)]
    pub mode: LoreMode,
}

/// 伏線の本文の役割 (spec 41)。1 つの本文に「プレイヤーに見せた」と「GM が語れ」の 2 役を
/// 持たせない — 作者が断片ごとに宣言する (E-2 で、見せた本文を次のターンに全モデルが語り直した)。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoreMode {
    /// GM にだけ渡す背景 (既定)。次のターンに「いま思い出された記憶」として、引用せずほのめかす素材になる。アプリは ◈ に畳む。
    #[default]
    Hint,
    /// プレイヤーに読ませる場面 (回想・裏側のエピソード・他人の内心)。発火時にそのまま表示し、GM には「表示済み・語り直すな・主人公は居合わせなかった中身を知らない」として渡す。
    Scene,
}

impl FiredBeat {
    /// この発火で想起された伏線のうち、プレイヤーに見せる場面 (`mode: scene`) の本文。
    pub fn scenes(&self) -> Vec<String> {
        self.recalled
            .iter()
            .filter(|f| f.mode == LoreMode::Scene)
            .map(|f| f.text.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect()
    }

    /// この発火で想起された伏線のうち、GM にだけ渡す背景 (`mode: hint`)。
    pub fn hints(&self) -> Vec<MemoryFragment> {
        self.recalled.iter().filter(|f| f.mode == LoreMode::Hint).cloned().collect()
    }
}

/// 発火列から、プレイヤーに見せた場面 (`mode: scene`) の本文を発火順に集める。
pub fn scene_texts(beats: &[FiredBeat]) -> Vec<String> {
    beats.iter().flat_map(FiredBeat::scenes).collect()
}

/// 発火列から、次のターンの GM に渡す背景 (`mode: hint`) を発火順に集める (`pending_lore` の素)。
pub fn hint_fragments(beats: &[FiredBeat]) -> Vec<MemoryFragment> {
    beats.iter().flat_map(FiredBeat::hints).collect()
}

/// 伏線・キャラ性格の recall の抽象。**可変状態は recall できない** ([`MemoryFragment`] のみ返す)。
///
/// `recall(cue)` は cue に関連する lore 断片を返す。`&self` であることが「Memoria は
/// 世界状態を変えない」ことの型レベルの保証になっている。
pub trait Memoria {
    /// cue (tag/id) に関連する lore を返す。該当無しなら空。
    fn recall(&self, cue: &str) -> Vec<MemoryFragment>;
}

/// 「recall しない」null 実装。recall を使わないターンループ/テストで `&()` を渡す。
impl Memoria for () {
    fn recall(&self, _cue: &str) -> Vec<MemoryFragment> {
        Vec::new()
    }
}

/// cosine 類似がこの閾値以上の fragment を recall する (exact id/tag 一致は score 1.0 で常に通過)。
const RECALL_THRESHOLD: f64 = 0.08;

/// fragment の検索対象テキスト (id + tags + 本文) を結合する。
fn document_of(f: &MemoryFragment) -> String {
    format!("{} {} {}", f.id, f.tags.join(" "), f.text)
}

/// 文字 bigram に分解する。日本語は単語境界が無いため文字 n-gram が頑健。
/// 空白は無視。1 文字しか無ければ unigram にフォールバック。
fn bigrams(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    match chars.len() {
        0 => Vec::new(),
        1 => vec![chars[0].to_string()],
        _ => chars.windows(2).map(|w| w.iter().collect()).collect(),
    }
}

/// 語の出現頻度 (TF)。
fn term_freq(tokens: &[String]) -> HashMap<String, f64> {
    let mut tf = HashMap::new();
    for t in tokens {
        *tf.entry(t.clone()).or_insert(0.0) += 1.0;
    }
    tf
}

/// 疎ベクトルの内積 (小さい方を走査)。
fn dot(a: &HashMap<String, f64>, b: &HashMap<String, f64>) -> f64 {
    let (small, big) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    small.iter().filter_map(|(k, v)| big.get(k).map(|w| v * w)).sum()
}

/// L2 ノルム。
fn l2(v: &HashMap<String, f64>) -> f64 {
    v.values().map(|x| x * x).sum::<f64>().sqrt()
}

/// 実装: ロード済み lore への **文字 bigram TF-IDF cosine の semantic recall**。
///
/// 構築時に各 fragment の TF-IDF ベクトルと IDF (コーパス統計) を前計算する。recall は cue を
/// 同じ方式でベクトル化し cosine を取る。embedding 版に差し替えても利用側 (resolve_recall / CLI) は無変更。
#[derive(Debug, Clone, Default)]
pub struct LoreStore {
    fragments: Vec<MemoryFragment>,
    /// bigram -> IDF (smoothed)。コーパス (fragments) から算出。
    idf: HashMap<String, f64>,
    /// fragments と整列した TF-IDF ベクトル。
    vectors: Vec<HashMap<String, f64>>,
    /// vectors の L2 ノルム (cosine 用に前計算)。
    norms: Vec<f64>,
}

impl LoreStore {
    pub fn new(fragments: Vec<MemoryFragment>) -> Self {
        let n = fragments.len() as f64;
        // 各 fragment の bigram TF。
        let tfs: Vec<HashMap<String, f64>> = fragments
            .iter()
            .map(|f| term_freq(&bigrams(&document_of(f))))
            .collect();
        // DF (出現 fragment 数) → IDF (smoothed: ln((N+1)/(df+1)) + 1)。
        let mut df: HashMap<String, f64> = HashMap::new();
        for tf in &tfs {
            for k in tf.keys() {
                *df.entry(k.clone()).or_insert(0.0) += 1.0;
            }
        }
        let idf: HashMap<String, f64> = df
            .into_iter()
            .map(|(k, d)| (k, ((n + 1.0) / (d + 1.0)).ln() + 1.0))
            .collect();
        // TF-IDF ベクトルと L2 ノルム。
        let vectors: Vec<HashMap<String, f64>> = tfs
            .iter()
            .map(|tf| {
                tf.iter()
                    .map(|(k, t)| (k.clone(), t * idf.get(k).copied().unwrap_or(1.0)))
                    .collect()
            })
            .collect();
        let norms = vectors.iter().map(l2).collect();
        Self { fragments, idf, vectors, norms }
    }

    pub fn len(&self) -> usize {
        self.fragments.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fragments.is_empty()
    }

    /// cue を TF-IDF ベクトル化する (IDF はコーパスから流用、未知 bigram は idf=1.0)。
    fn vectorize(&self, cue: &str) -> HashMap<String, f64> {
        term_freq(&bigrams(cue))
            .iter()
            .map(|(k, t)| (k.clone(), t * self.idf.get(k).copied().unwrap_or(1.0)))
            .collect()
    }

    /// cue に対する各 fragment のスコア列 (fragments と整列)。exact id/tag 一致 = 1.0、
    /// 他は TF-IDF cosine (どちらも 0..=1)。[`Memoria::recall`] と chronicle retrieval
    /// (spec 08-A の `history_note`) が共用する。
    pub(crate) fn scores(&self, cue: &str) -> Vec<f64> {
        let cue_vec = self.vectorize(cue);
        let cue_norm = l2(&cue_vec);
        self.fragments
            .iter()
            .enumerate()
            .map(|(i, f)| {
                // authored cue の exact id/tag 一致は意味類似に依らず保証 (旧 exact 挙動の上位互換)。
                if f.id == cue || f.tags.iter().any(|t| t == cue) {
                    1.0
                } else if cue_norm == 0.0 || self.norms[i] == 0.0 {
                    0.0
                } else {
                    dot(&cue_vec, &self.vectors[i]) / (cue_norm * self.norms[i])
                }
            })
            .collect()
    }
}

impl Memoria for LoreStore {
    fn recall(&self, cue: &str) -> Vec<MemoryFragment> {
        let scores = self.scores(cue);
        // **exact wins (2026-07-09)**: cue が id/tag と完全一致 (score 1.0) したら、
        // その完全一致だけを返す — 作者が正確な cue を書いた = 狙いの断言なので、語彙の似た
        // 別フラグメントを 0.08 の cosine ノイズで巻き込まない。**exact が一つも無いときだけ**
        // fuzzy (cosine ≥ 閾値) にフォールバックし、曖昧 cue でも近い伏線を拾う旧挙動を保つ。
        let cutoff = if scores.iter().any(|&s| s >= 1.0) { 1.0 } else { RECALL_THRESHOLD };
        let mut scored: Vec<(usize, f64)> = scores
            .into_iter()
            .enumerate()
            .filter(|(_, score)| *score >= cutoff)
            .collect();
        // score 降順、同点は id 昇順で決定論的に。
        scored.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| self.fragments[a.0].id.cmp(&self.fragments[b.0].id))
        });
        scored.into_iter().map(|(i, _)| self.fragments[i].clone()).collect()
    }
}

/// 発火した反応ビートに、Memoria から recall した伏線を解決したもの (FiredTrigger の harness 拡張)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiredBeat {
    pub id: TriggerId,
    /// authored な静的語り (トリガー定義の narration)。
    pub narration: String,
    /// `recall` cue を Memoria で解決して得た伏線。cue が無い/該当無しなら空。
    pub recalled: Vec<MemoryFragment>,
    /// 発火時のイベント CG (画像 ID)。`FiredTrigger.image` を passthrough (解決は提示層)。
    pub image: Option<String>,
    /// イベント CG の表示モード。`FiredTrigger.image_mode` を passthrough。
    pub image_mode: Option<ImageMode>,
    /// イベント CG の保持 (show=消すまで / hide=消す)。`FiredTrigger.image_hold` を passthrough。
    pub image_hold: Option<ImageHold>,
    /// 発火時の SE (効果音 ID)。`FiredTrigger.sound` を passthrough (再生は提示層)。
    pub sound: Option<String>,
}

/// 発火トリガー列の `recall` cue を Memoria で解決し [`FiredBeat`] 列にする。
///
/// **純粋 retrieval** — 可変世界状態には一切触れない (Memoria の不変条件を体現)。
/// `gm_core` の [`apply`](gm_core::apply) が返した `fired` をこれに通すのが memoria_bridge の本体。
pub fn resolve_recall<M: Memoria>(memoria: &M, fired: &[FiredTrigger]) -> Vec<FiredBeat> {
    fired
        .iter()
        .map(|f| FiredBeat {
            id: f.id.clone(),
            narration: f.narration.clone(),
            recalled: f
                .recall
                .as_deref()
                .map(|cue| memoria.recall(cue))
                .unwrap_or_default(),
            image: f.image.clone(),
            image_mode: f.image_mode,
            image_hold: f.image_hold,
            sound: f.sound.clone(),
        })
        .collect()
}

/// `dir` 直下の `*.yaml` を各 [`MemoryFragment`] として読み、[`LoreStore`] を作る。
/// **ファイル名 (拡張子なし) が `id`**。`dir` が無ければ空 (伏線無しシナリオは正常)。
/// I/O ゆえ engine ではなく harness の責務 (`load_characters` と同型)。
pub fn load_lore(dir: &Path) -> Result<LoreStore, HarnessError> {
    let mut fragments = Vec::new();
    if !dir.is_dir() {
        return Ok(LoreStore::new(fragments));
    }
    let entries = std::fs::read_dir(dir).map_err(|e| HarnessError::LoreLoad {
        path: dir.display().to_string(),
        detail: e.to_string(),
    })?;
    let mut paths: Vec<_> = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|e| HarnessError::LoreLoad {
                path: dir.display().to_string(),
                detail: e.to_string(),
            })?
            .path();
        if path.extension().and_then(|e| e.to_str()) == Some("yaml") {
            paths.push(path);
        }
    }
    paths.sort(); // ファイル名順で決定論的に。
    for path in paths {
        let id = match path.file_stem().and_then(|s| s.to_str()) {
            Some(s) => s.to_string(),
            None => continue,
        };
        let text = std::fs::read_to_string(&path).map_err(|e| HarnessError::LoreLoad {
            path: path.display().to_string(),
            detail: e.to_string(),
        })?;
        let mut frag: MemoryFragment =
            serde_yaml::from_str(&text).map_err(|e| HarnessError::LoreLoad {
                path: path.display().to_string(),
                detail: e.to_string(),
            })?;
        frag.id = id; // ファイル名を id に充填 (load_characters と同じ規約)。
        fragments.push(frag);
    }
    Ok(LoreStore::new(fragments))
}

// =============================================================================
// PoC: memoria_bridge の実証 (Red→Green)
// トリガー発火 → recall cue → Memoria が伏線を返す。可変状態は Memoria に無いことを構造で保証。
// =============================================================================
#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> LoreStore {
        LoreStore::new(vec![
            MemoryFragment {
                id: "childhood_promise".into(),
                tags: vec!["約束".into(), "幼少期".into()],
                text: "幼い二人は、丘の上の古い樫の木の下で「いつか必ず戻る」と指切りをした。".into(),
                mode: LoreMode::Hint,
            },
            MemoryFragment {
                id: "alice_sweet_tooth".into(),
                tags: vec!["性格".into()],
                text: "アリスは甘いものに目がなく、緊張すると蜂蜜飴を舐める癖がある。".into(),
                mode: LoreMode::Hint,
            },
        ])
    }

    fn fired(id: &str, recall: Option<&str>) -> FiredTrigger {
        FiredTrigger {
            id: id.into(),
            narration: "（反応ビートの語り）".into(),
            recall: recall.map(|s| s.into()),
            image: None,
            image_hold: None,
            image_mode: None,
            sound: None,
        }
    }

    /// 【id recall (上位互換)】cue が id に一致すると score 1.0 で最上位に返る。
    #[test]
    fn recall_by_id_returns_lore() {
        let got = store().recall("childhood_promise");
        assert!(!got.is_empty());
        assert_eq!(got[0].id, "childhood_promise", "exact id 一致は最上位");
        assert!(got[0].text.contains("指切り"), "伏線の本文が返る");
    }

    /// 【tag recall (上位互換)】cue が tag に一致しても最上位で hit する。
    #[test]
    fn recall_by_tag_returns_lore() {
        let got = store().recall("幼少期");
        assert!(!got.is_empty());
        assert_eq!(got[0].id, "childhood_promise", "exact tag 一致は最上位");
    }

    /// 【該当無し】無関係な cue は空を返す (捏造しない)。
    #[test]
    fn recall_miss_is_empty() {
        assert!(store().recall("竜と魔法の城砦").is_empty());
    }

    /// 【semantic】exact 一致でない cue でも、本文に bigram が重なれば cosine で hit する。
    /// 「樫の木の下の誓い」は id/tag のどれとも一致しないが、伏線本文 (樫の木/誓) と意味的に近い。
    #[test]
    fn recall_ranks_semantically_related_cue() {
        let got = store().recall("樫の木の下で誓った");
        assert!(!got.is_empty(), "exact 一致でなくても近い伏線を引く");
        assert_eq!(got[0].id, "childhood_promise", "最も近い伏線が最上位");
    }

    /// 【exact wins (2026-07-09)】cue が tag/id と完全一致したら、語彙の似た別フラグメントを
    /// fuzzy で巻き込まず**完全一致だけ**を返す。完全一致は「作者が狙いを断言した」シグナル
    /// なので、0.08 の cosine ノイズを混ぜない。exact が無いときだけ fuzzy へフォールバックする。
    #[test]
    fn exact_tag_match_suppresses_fuzzy_siblings() {
        // mujinto 型: 大きく語彙の似た 2 フラグメント (原始社会/配偶者選択/本能 を共有)。
        let store = LoreStore::new(vec![
            MemoryFragment {
                id: "female_instinct".into(),
                tags: vec!["メスの配偶者選択".into()],
                text: "原始社会におけるメスの配偶者選択の本能。強い保護能力と資源獲得能力を持つオスを選ぶ。"
                    .into(),
                mode: LoreMode::Hint,
            },
            MemoryFragment {
                id: "male_instinct".into(),
                tags: vec!["オスの配偶者選択".into()],
                text: "原始社会におけるオスの配偶者選択の本能。若さと健康を示すメスを選ぶ。".into(),
                mode: LoreMode::Hint,
            },
        ]);
        let got = store.recall("メスの配偶者選択");
        assert_eq!(
            got.len(),
            1,
            "完全一致だけを返す (語彙の似た兄弟を巻き込まない): {:?}",
            got.iter().map(|f| f.id.clone()).collect::<Vec<_>>()
        );
        assert_eq!(got[0].id, "female_instinct");

        // exact が無い曖昧 cue では従来どおり fuzzy が近いものを拾う (フォールバック不変)。
        let fuzzy = store.recall("配偶者を選ぶ本能について");
        assert!(!fuzzy.is_empty(), "exact 不在なら fuzzy が働く");
    }

    /// 【ランク】cue に近い方の伏線が先頭に来る (cosine 降順)。
    #[test]
    fn recall_ranks_closest_first() {
        let got = store().recall("甘い飴をなめる癖");
        assert!(!got.is_empty());
        assert_eq!(got[0].id, "alice_sweet_tooth", "性格の伏線が約束より上位");
    }

    /// 【橋渡し】発火トリガーの cue を Memoria で解決すると FiredBeat に伏線が載る。
    #[test]
    fn resolve_recall_bridges_fire_to_lore() {
        let fired = vec![fired("recall_promise", Some("childhood_promise"))];
        let beats = resolve_recall(&store(), &fired);
        assert_eq!(beats.len(), 1);
        assert_eq!(beats[0].id, "recall_promise");
        assert!(!beats[0].recalled.is_empty(), "cue が伏線に解決される");
        assert!(beats[0].recalled[0].text.contains("樫の木"), "最上位は cue に最も近い伏線");
    }

    /// 【cue 無し】recall を持たないトリガーは伏線を引かない (静的な反応ビート)。
    #[test]
    fn trigger_without_cue_recalls_nothing() {
        let beats = resolve_recall(&store(), &[fired("plain_beat", None)]);
        assert!(beats[0].recalled.is_empty());
    }

    /// 【SE/CG passthrough (Phase 3)】発火トリガーの `sound`/`image` を `resolve_recall` が
    /// `FiredBeat` へそのまま運ぶ (純粋 retrieval — 解決は提示層、ここは passthrough のみ)。
    #[test]
    fn resolve_recall_carries_sound_and_image() {
        let mut f = fired("rockfall", None);
        f.sound = Some("rockfall.ogg".into());
        f.image = Some("rockfall.svg".into());
        let beats = resolve_recall(&store(), &[f]);
        assert_eq!(beats[0].sound.as_deref(), Some("rockfall.ogg"), "SE を passthrough");
        assert_eq!(beats[0].image.as_deref(), Some("rockfall.svg"), "CG も passthrough");
    }

    /// 【spec 41 役割の宣言】`mode` は省略で hint (今までの意味 = GM が織り込む背景)、`scene` を読め、
    /// 未知の値は読み込みで落ちる (黙って hint に倒すと、作者の「見せる」宣言が消える)。
    #[test]
    fn lore_mode_defaults_to_hint_and_reads_scene() {
        let f: MemoryFragment = serde_yaml::from_str("text: 背景").unwrap();
        assert_eq!(f.mode, LoreMode::Hint, "省略は hint (後方互換)");
        let f: MemoryFragment = serde_yaml::from_str("mode: scene\ntext: 場面").unwrap();
        assert_eq!(f.mode, LoreMode::Scene);
        let f: MemoryFragment = serde_yaml::from_str("mode: hint\ntext: 背景").unwrap();
        assert_eq!(f.mode, LoreMode::Hint);
        assert!(serde_yaml::from_str::<MemoryFragment>("mode: show\ntext: x").is_err(), "未知の値は落ちる");
    }

    /// 【spec 41 振り分け】1 回の発火で想起された伏線を、見せる場面 (scene) と GM にだけ渡す背景 (hint)
    /// に分ける。発火順を保ち、scene の本文は前後の空白を落とす。
    #[test]
    fn fired_beats_split_scenes_and_hints() {
        let frag = |id: &str, text: &str, mode| MemoryFragment { id: id.into(), tags: vec![], text: text.into(), mode };
        let beat = |recalled| FiredBeat {
            id: "t".into(),
            narration: "るか「…」".into(),
            recalled,
            image: None,
            image_mode: None,
            image_hold: None,
            sound: None,
        };
        let beats = vec![
            beat(vec![frag("a", "  ——昔から、そうだった。\n", LoreMode::Scene), frag("b", "背景 1", LoreMode::Hint)]),
            beat(vec![frag("c", "裏側のエピソード", LoreMode::Scene), frag("d", "背景 2", LoreMode::Hint)]),
        ];
        assert_eq!(scene_texts(&beats), vec!["——昔から、そうだった。".to_string(), "裏側のエピソード".to_string()]);
        let hints: Vec<String> = hint_fragments(&beats).into_iter().map(|f| f.id).collect();
        assert_eq!(hints, vec!["b", "d"], "hint だけが pending_lore の素になる");
    }

    /// 【null Memoria】`()` は常に空を返す (recall を使わない経路)。
    #[test]
    fn unit_memoria_recalls_nothing() {
        let beats = resolve_recall(&(), &[fired("recall_promise", Some("childhood_promise"))]);
        assert!(beats[0].recalled.is_empty());
    }

    /// リポジトリの `memoria/` から伏線がロードでき、ファイル名が id になる。
    #[test]
    fn loads_lore_from_repo_memoria_dir() {
        let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/memoria"));
        let store = load_lore(dir).expect("memoria/ をロードできる");
        let got = store.recall("childhood_promise");
        assert!(!got.is_empty(), "ファイル名 childhood_promise が id になる");
        assert_eq!(got[0].id, "childhood_promise");
        assert!(!got[0].text.trim().is_empty(), "伏線の本文がある");
    }

    /// 存在しないディレクトリは空 (伏線無しは正常)。
    #[test]
    fn missing_lore_dir_is_empty() {
        assert!(load_lore(Path::new("/no/such/dir/xyz")).unwrap().is_empty());
    }
}
