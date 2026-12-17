//! 即興の設定の台帳 (spec 42 Phase A)。
//!
//! GM が語りで決めた設定 (呼び方・外見・出身…) を**別の役割の LLM で抜き出し**、鍵
//! `(subject, predicate, qualifier)` で並べて、同じ鍵で値が変わったところを**決定論で**見せる。
//! Jev (spec 32) の `out_of_scope` = 「GM の即興どうしの矛盾は照合の相手が無い」への処方。
//!
//! # 設計の核
//! - **観測だけ。** 却下も還流もしない。engine・`run_turn`・prompt に触らない (Phase A)。
//! - **入力は GM が書いた語りだけ** (`StateDelta.narration` の `plain_for_gm`)。ビート・判定の結末・
//!   想起された memoria・要約は入れない — 書き手が GM でない文から取ると、作者の設定を即興として
//!   数える (Phase 0 で 5 経路の実物を見た。spec 42「入力の境界」)。
//! - **抽出 (LLM) と照合 (決定論) を分ける。** LLM が返すのは行の候補だけで、鍵の解決・語彙の照合・
//!   棚分けはこの module の純関数。測定の道具 `measure/spec42_phase0/ledger.py` の移植で、
//!   Phase 0 の数はこの規則で取った。
//! - **取り下げは墓標。** 行は消さない。取り下げた値が再び出たら候補に出す。
//! - **印は意味の一致の証拠ではない。** 畳むのは外見だけで、色・左右・数字・否定の並びが同じとき
//!   だけ (Phase 0 でマルタの本物の矛盾 3 行のうち 2 行に「包含」が付いた)。

use std::collections::{BTreeMap, BTreeSet};

use gm_core::{GameState, Scenario, PLAYER};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::HarnessError;

/// 呼び方の述語 (修飾 = 相手)。揺れの記録の棚に分ける (spec 42 Q6)。
pub const CALLING: &str = "呼び方";
/// 外見の述語 (修飾 = 部位)。印のついたぶつかりを畳む唯一の述語 (spec 42 Q7)。
pub const APPEARANCE: &str = "外見";

/// 述語の語彙 v1 (Phase 0 の `PREDICATES`)。`(名前, 修飾が要るか, 照合するか)`。
///
/// 過去の出来事と約束は自由文で、一致で比べると言い換えが全部ぶつかるので**記録だけ**。
pub const PREDICATES: &[(&str, bool, bool)] = &[
    ("本名", false, true),
    (CALLING, true, true),
    ("年齢", false, true),
    ("性別", false, true),
    ("誕生日", false, true),
    ("出身", false, true),
    ("住まい", false, true),
    ("職業・所属", false, true),
    ("家族", true, true),
    ("関係", true, true),
    ("目標・志望", false, true),
    ("体質", true, true),
    (APPEARANCE, true, true),
    ("好き嫌い", true, true),
    ("過去の出来事", true, false),
    ("約束", true, false),
];

const QUALIFIER_HINTS: &[(&str, &str)] = &[
    (CALLING, "相手 (誰をそう呼ぶか)"),
    ("家族", "続柄 (妹・父 など)。値は名前"),
    ("関係", "相手。値は関係 (恋人・幼なじみ など)"),
    ("体質", "項目 (アレルギー・持病 など)"),
    (APPEARANCE, "部位 (髪・目・傷 など)"),
    ("好き嫌い", "対象。値は「好き」か「嫌い」"),
    ("過去の出来事", "見出し (いつ・何の話か)"),
    ("約束", "相手"),
];

/// 修飾が人物の述語。修飾も subject と同じ規則で id に解決する (書き方で鍵が割れないように)。
const PERSON_QUALIFIED: &[&str] = &[CALLING, "関係", "約束"];
/// 値が人物の述語 (修飾は続柄)。値も id に解決する。
const PERSON_VALUED: &[&str] = &["家族"];
const PLAYER_ALIASES: &[&str] = &["player", "主人公", "あなた", "you"];
const HONORIFICS: &[&str] = &["さん", "ちゃん", "くん", "君", "様", "さま", "先生", "殿"];

/// 人物の一覧に添える profile の冒頭の字数 (別の呼び方を id に寄せる手がかり。Phase 0 と同じ)。
pub const NOTE_CHARS: usize = 80;
/// 隔離 2 割超を知らせる最小の隔離の件数 (少数での誤報を避ける)。
pub const QUARANTINE_ALERT_MIN: u32 = 10;
/// 抽出 1 回のタイムアウト (秒)。要約と同じ 60 秒。
pub const EXTRACT_TIMEOUT_SECS: u64 = 60;

// --- 正規化 -------------------------------------------------------------------

/// NFKC・空白の除去・末尾の句点の除去・小文字化 (既成事実の dedup と同じ向き)。
pub fn normalize(s: &str) -> String {
    let n: String = s.nfkc().filter(|c| !c.is_whitespace()).collect();
    n.trim_end_matches(['。', '.']).to_lowercase()
}

fn strip_honorific(n: &str) -> &str {
    for h in HONORIFICS {
        if let Some(rest) = n.strip_suffix(h) {
            if !rest.is_empty() {
                return rest;
            }
        }
    }
    n
}

const KANJI_DIGITS: &str = "〇一二三四五六七八九";

fn kanji_digit(c: char) -> Option<u32> {
    KANJI_DIGITS.chars().position(|k| k == c).map(|i| i as u32)
}

/// 漢数字の並びを算用数字にする (「一九」→ 19、「二十」→ 20、「十九」→ 19)。百以上は扱わない。
pub fn kanji_to_digits(s: &str) -> String {
    let mut out = String::new();
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.is_empty() {
            return;
        }
        out.push_str(&convert_run(run));
        run.clear();
    };
    for c in s.chars() {
        if kanji_digit(c).is_some() || c == '十' {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

fn convert_run(run: &str) -> String {
    if let Some((a, b)) = run.split_once('十') {
        let (ac, bc) = (a.chars().count(), b.chars().count());
        if ac > 1 || bc > 1 || b.contains('十') {
            return run.to_string();
        }
        let tens = a.chars().next().and_then(kanji_digit).unwrap_or(1);
        let ones = b.chars().next().and_then(kanji_digit).unwrap_or(0);
        return (tens * 10 + ones).to_string();
    }
    run.chars()
        .filter_map(kanji_digit)
        .map(|d| char::from_digit(d, 10).unwrap_or('0'))
        .collect()
}

// --- 印と畳む規則 ---------------------------------------------------------------

/// 分類の手がかりの印。**判定には使わない** (表示と畳む規則の材料だけ)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hint {
    /// 片方がもう片方を含む (「透き通った碧眼」→「碧眼」)。
    Containment,
    /// 間の修飾が落ちただけ (「編み込まれた黄金の髪」→「編み込まれた髪」)。
    Omission,
    /// 語順の入れ替え (「金髪を編み込んだ」→「編み込んだ金髪」)。
    Reorder,
}

impl Hint {
    pub fn label(self) -> &'static str {
        match self {
            Hint::Containment => "包含",
            Hint::Omission => "省略",
            Hint::Reorder => "語順",
        }
    }
}

/// 2 つの値の印 (正規化と漢数字の変換をしてから見る)。包含 → 省略 → 語順 の順で最初に当たったもの。
pub fn hint(a: &str, b: &str) -> Option<Hint> {
    let p = kanji_to_digits(&normalize(a));
    let n = kanji_to_digits(&normalize(b));
    if p.is_empty() || n.is_empty() {
        return None;
    }
    if p.contains(&n) || n.contains(&p) {
        return Some(Hint::Containment);
    }
    let (short, long) = if p.chars().count() <= n.chars().count() { (&p, &n) } else { (&n, &p) };
    let sc: Vec<char> = short.chars().collect();
    let lc: Vec<char> = long.chars().collect();
    // 短すぎる値は何にでも当たるので 4 字以上。
    if sc.len() < 4 {
        return None;
    }
    if sc.first() == lc.first() && sc.last() == lc.last() {
        let mut it = lc.iter();
        if sc.iter().all(|c| it.any(|l| l == c)) {
            return Some(Hint::Omission);
        }
    }
    let mut pool: BTreeMap<char, i64> = BTreeMap::new();
    for c in &lc {
        *pool.entry(*c).or_default() += 1;
    }
    let covered = sc.iter().all(|c| {
        let e = pool.entry(*c).or_default();
        *e -= 1;
        *e >= 0
    });
    covered.then_some(Hint::Reorder)
}

const COLOR_CHARS: &str = "黒白赤青碧緑金銀茶灰紫桃橙黄紅蒼翠朱藍";

/// 保護語の並び (色の字・左右・数字の並び・否定)。印がついても、この並びが違えば畳まない —
/// 「銀の左目と金の右目」→「金の左目と銀の右目」は字の集合が同じでも意味が逆。
pub fn protected_tokens(s: &str) -> Vec<String> {
    let t = kanji_to_digits(&normalize(s));
    let cs: Vec<char> = t.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c.is_ascii_digit() {
            let start = i;
            while i < cs.len() && cs[i].is_ascii_digit() {
                i += 1;
            }
            out.push(cs[start..i].iter().collect());
            continue;
        }
        if c == 'な' && cs.get(i + 1) == Some(&'い') {
            out.push("ない".to_string());
            i += 2;
            continue;
        }
        if COLOR_CHARS.contains(c) || "左右無非未不".contains(c) {
            out.push(c.to_string());
        }
        i += 1;
    }
    out
}

/// 表示の既定で畳むか (spec 42「畳む規則」): 外見・印あり・保護語の並びが同じ、の 3 つ全部。
pub fn folds(predicate: &str, hint: Option<Hint>, a: &str, b: &str) -> bool {
    predicate == APPEARANCE && hint.is_some() && protected_tokens(a) == protected_tokens(b)
}

// --- 語彙 ---------------------------------------------------------------------

/// 抽出器に見せる名前空間と語彙。盤面から組む (純関数)。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClaimVocab {
    /// 宣言済みの人物 id → 表示名 (主人公は含めない)。
    pub characters: BTreeMap<String, String>,
    pub player_name: String,
    /// 宣言済みの場所 id → 表示名 (`title`)。
    pub locations: BTreeMap<String, String>,
    /// その盤面の attributes のキー (述語の語彙に足す)。
    pub attr_keys: BTreeSet<String>,
    /// id → profile の冒頭 [`NOTE_CHARS`] 字 (`player` を含む)。
    pub notes: BTreeMap<String, String>,
}

/// subject の種類 (抽出器が書く。即興の人物だけを `~名前` で受け入れるのに使う)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubjectKind {
    Person,
    Place,
    Other,
}

impl ClaimVocab {
    pub fn from_scenario(scenario: &Scenario, state: &GameState) -> Self {
        let note = |p: &str| -> Option<String> {
            let collapsed = p.split_whitespace().collect::<Vec<_>>().join(" ");
            (!collapsed.is_empty()).then(|| collapsed.chars().take(NOTE_CHARS).collect())
        };
        let mut v = ClaimVocab {
            player_name: scenario.protagonist.name.trim().to_string(),
            ..Default::default()
        };
        if let Some(n) = note(&scenario.protagonist.profile) {
            v.notes.insert(PLAYER.to_string(), n);
        }
        for (id, def) in &scenario.characters {
            v.characters.insert(id.clone(), def.name.trim().to_string());
            if let Some(n) = note(&def.profile) {
                v.notes.insert(id.clone(), n);
            }
            v.attr_keys.extend(def.attributes.keys().cloned());
        }
        for (id, loc) in &scenario.locations {
            v.locations.insert(id.clone(), loc.title.trim().to_string());
        }
        for (entity, attrs) in &state.attributes {
            v.attr_keys.extend(attrs.keys().cloned());
            if entity != PLAYER {
                v.characters.entry(entity.clone()).or_default();
            }
        }
        v
    }

    /// 述語を語彙に照らす → `(正式名, 修飾が要るか, 照合するか)`。固定の語彙が先、次に属性のキー。
    pub fn predicate(&self, raw: &str) -> Option<(String, bool, bool)> {
        let n = normalize(raw);
        PREDICATES
            .iter()
            .find(|(p, _, _)| normalize(p) == n)
            .map(|(p, q, c)| (p.to_string(), *q, *c))
            .or_else(|| {
                self.attr_keys
                    .iter()
                    .find(|k| normalize(k) == n)
                    .map(|k| (k.clone(), false, true))
            })
    }

    /// 宣言済みの人物 id / `player` / `@場所 id` / `~即興の人物` / `None` (隔離)。
    pub fn resolve(&self, raw: &str, kind: SubjectKind) -> Option<String> {
        let n = normalize(raw);
        if n.is_empty() {
            return None;
        }
        let stripped = strip_honorific(&n).to_string();
        let hit = |x: &str| {
            let x = normalize(x);
            !x.is_empty() && (x == n || x == stripped)
        };
        if PLAYER_ALIASES.iter().any(|a| hit(a)) || hit(&self.player_name) {
            return Some(PLAYER.to_string());
        }
        for (id, name) in &self.characters {
            if hit(id) || hit(name) {
                return Some(id.clone());
            }
        }
        for (id, name) in &self.locations {
            if hit(id) || hit(name) {
                return Some(format!("@{id}"));
            }
        }
        (kind == SubjectKind::Person).then(|| format!("~{stripped}"))
    }

    /// 人が読む名前 (表示用)。`player` は主人公の名前、`@場所` は表示名、`~名前` は名前。
    pub fn label(&self, id: &str) -> String {
        if id == PLAYER {
            return if self.player_name.is_empty() { "主人公".into() } else { self.player_name.clone() };
        }
        if let Some(rest) = id.strip_prefix('@') {
            return self
                .locations
                .get(rest)
                .filter(|n| !n.is_empty())
                .cloned()
                .unwrap_or_else(|| rest.to_string());
        }
        if let Some(rest) = id.strip_prefix('~') {
            return rest.to_string();
        }
        self.characters.get(id).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| id.to_string())
    }

    fn person(&self, raw: &str) -> Option<String> {
        self.resolve(raw, SubjectKind::Person).filter(|r| !r.starts_with('~'))
    }
}

// --- 入口 ---------------------------------------------------------------------

/// 入口を通った 1 行 (台帳の行になる前)。
#[derive(Debug, Clone, PartialEq)]
pub struct NewClaim {
    pub subject: String,
    pub predicate: String,
    pub qualifier: String,
    pub value: String,
    pub value_key: String,
    pub change: bool,
    pub comparable: bool,
}

/// 入口の判定。隔離と拒否はセーブに入れず `logs/claims.jsonl` にだけ書く。
#[derive(Debug, Clone, PartialEq)]
pub enum Entrance {
    Accepted(NewClaim),
    /// 語彙の外・修飾の欠落・subject を解決できない (出口 = 語彙 / 別名表 / 誤り、spec 42)。
    Quarantined(&'static str),
    /// 形が壊れている (数えるだけ)。
    Rejected(&'static str),
}

/// 文字列の欄 (数値は文字列にする・真偽値は不可)。`Err(())` = 形の誤り、`Ok(None)` = 欠落。
fn str_field(raw: &serde_json::Value, name: &str) -> Result<Option<String>, ()> {
    match raw.get(name) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) => Ok(Some(s.trim().to_string())),
        Some(serde_json::Value::Number(n)) => Ok(Some(n.to_string())),
        Some(_) => Err(()),
    }
}

/// 抽出器の 1 行を受理・隔離・拒否に分ける (純関数・Phase 0 の `entrance` の移植)。
pub fn entrance(raw: &serde_json::Value, v: &ClaimVocab) -> Entrance {
    if !raw.is_object() {
        return Entrance::Rejected("not_object");
    }
    let subject_raw = match raw.get("subject").and_then(|s| s.as_str()).map(str::trim) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => return Entrance::Rejected("subject_not_string"),
    };
    let pred_raw = match raw.get("predicate").and_then(|s| s.as_str()).map(str::trim) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => return Entrance::Rejected("predicate_not_string"),
    };
    let value = match str_field(raw, "value") {
        Ok(Some(s)) if !s.is_empty() => s,
        _ => return Entrance::Rejected("value_missing"),
    };
    let qualifier = match str_field(raw, "qualifier") {
        Ok(q) => q.unwrap_or_default(),
        Err(()) => return Entrance::Rejected("qualifier_not_string"),
    };
    let kind = match raw.get("subject_kind").and_then(|k| k.as_str()) {
        Some("person") => SubjectKind::Person,
        Some("place") => SubjectKind::Place,
        _ => SubjectKind::Other,
    };
    let change = raw.get("change").and_then(|c| c.as_bool()) == Some(true);

    let Some((predicate, qualified, comparable)) = v.predicate(&pred_raw) else {
        return Entrance::Quarantined("predicate_out_of_vocab");
    };
    if qualified && qualifier.is_empty() {
        return Entrance::Quarantined("qualifier_missing");
    }
    let Some(subject) = v.resolve(&subject_raw, kind) else {
        return Entrance::Quarantined("subject_unresolved");
    };
    let qualifier = if !qualified {
        String::new()
    } else if PERSON_QUALIFIED.contains(&predicate.as_str()) {
        v.resolve(&qualifier, SubjectKind::Person).unwrap_or_else(|| normalize(&qualifier))
    } else {
        normalize(&qualifier)
    };
    let value_key = if PERSON_VALUED.contains(&predicate.as_str()) {
        v.resolve(&value, SubjectKind::Person).unwrap_or_else(|| normalize(&value))
    } else {
        normalize(&value)
    };
    Entrance::Accepted(NewClaim { subject, predicate, qualifier, value, value_key, change, comparable })
}

// --- 台帳 ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowKind {
    #[default]
    Claim,
    /// 墓標 (`target` の行を取り下げた)。
    Retract,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grade {
    #[default]
    Improvised,
    User,
    Authored,
}

/// 台帳の 1 行 (追記だけ)。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ClaimRow {
    pub id: u32,
    pub turn: u32,
    #[serde(default)]
    pub kind: RowKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<u32>,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub predicate: String,
    #[serde(default)]
    pub qualifier: String,
    /// 抽出器が書いたまま (表示用)。
    #[serde(default)]
    pub value: String,
    /// 比較の鍵 ([`normalize`]、家族は人物の解決後)。
    #[serde(default)]
    pub value_key: String,
    #[serde(default)]
    pub grade: Grade,
    /// 抽出器が「この語りの中で値が変わった」と判定したか。**記録だけで何にも使わない** (Q5)。
    #[serde(default)]
    pub change: bool,
}

impl ClaimRow {
    fn key(&self) -> (&str, &str, &str) {
        (&self.subject, &self.predicate, &self.qualifier)
    }
}

/// SessionSave.claims。正本の外 (既成事実と同じ境界)。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ClaimLedger {
    #[serde(default)]
    pub rows: Vec<ClaimRow>,
    /// 抽出できたターンの数。
    #[serde(default)]
    pub extracted_turns: u32,
    /// 抽出に失敗したターン (未抽出として数える)。
    #[serde(default)]
    pub failed_turns: Vec<u32>,
    /// 隔離の累計 (中身は logs/claims.jsonl)。
    #[serde(default)]
    pub quarantined: u32,
    /// 隔離 2 割超を初めて知らせたターン (それより後は締めの数えから分ける)。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quarantine_alert_turn: Option<u32>,
}

/// 値ごとの回数 (呼び方の揺れ・呼び方の表)。
#[derive(Debug, Clone, PartialEq)]
pub struct ValueCount {
    /// 最初に出た書き方。
    pub value: String,
    pub count: u32,
    pub first_turn: u32,
    pub last_turn: u32,
}

/// 呼び方の揺れ: 話し手 × 相手に、それまで出ていない値が出た。
#[derive(Debug, Clone, PartialEq)]
pub struct CallingDrift {
    pub speaker: String,
    pub target: String,
    pub value: String,
    /// それまでの値 (回数の多い順)。
    pub prior: Vec<ValueCount>,
}

/// 矛盾の候補: 同じ鍵の直前の有効な値と違う、または取り下げた値がもう一度出た。
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub subject: String,
    pub predicate: String,
    pub qualifier: String,
    pub prev_value: String,
    pub prev_turn: u32,
    pub value: String,
    /// 取り下げた値と同じ値が出た。
    pub reappeared: bool,
    pub hint: Option<Hint>,
    /// 表示の既定で畳む ([`folds`])。
    pub folded: bool,
}

/// 作者の設定との食い違い (等級の逆転): improvised の値が attributes の現在値と違う。
#[derive(Debug, Clone, PartialEq)]
pub struct AuthoredMismatch {
    pub subject: String,
    pub predicate: String,
    pub authored_value: String,
    pub value: String,
    pub hint: Option<Hint>,
}

/// 隔離・拒否の 1 行 (jsonl 用)。
#[derive(Debug, Clone, PartialEq)]
pub struct Setaside {
    pub reason: &'static str,
    pub raw: serde_json::Value,
}

/// 受理ターン 1 回の結果。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TurnClaims {
    /// 抽出の失敗 (未抽出のターン)。
    pub failed: Option<String>,
    pub accepted: u32,
    pub quarantined: Vec<Setaside>,
    pub rejected: Vec<Setaside>,
    pub calling: Vec<CallingDrift>,
    pub candidates: Vec<Candidate>,
    pub authored: Vec<AuthoredMismatch>,
    /// このターンで隔離 2 割超に達した。
    pub alert_raised: bool,
}

impl TurnClaims {
    /// 画面に 1 行出すべきことがあるか (揺れ・候補・食い違い・失敗・隔離 2 割超)。
    pub fn is_notable(&self) -> bool {
        self.failed.is_some()
            || self.alert_raised
            || !self.calling.is_empty()
            || !self.candidates.is_empty()
            || !self.authored.is_empty()
    }
}

/// 取り下げの拒否理由。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RetractError {
    NotFound,
    NotAClaim,
    AlreadyRetracted,
}

impl std::fmt::Display for RetractError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            RetractError::NotFound => "その行は台帳にありません",
            RetractError::NotAClaim => "取り下げの行は取り下げられません",
            RetractError::AlreadyRetracted => "その行は取り下げ済みです",
        })
    }
}

/// 件数 (「緑を単独で出さない」= 表示に必ず並べる数)。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClaimTotals {
    pub valid_rows: u32,
    pub extracted_turns: u32,
    pub failed_turns: u32,
    pub quarantined: u32,
    pub quarantine_alert_turn: Option<u32>,
}

/// 呼び方の表の 1 行 (話し手 × 相手)。
#[derive(Debug, Clone, PartialEq)]
pub struct CallingRow {
    pub speaker: String,
    pub target: String,
    pub values: Vec<ValueCount>,
}

/// 作者の値 (GameState.attributes の現在値) → `(entity, key) → value`。抽出しない (決定論)。
pub fn authored_values(state: &GameState) -> BTreeMap<(String, String), String> {
    state
        .attributes
        .iter()
        .flat_map(|(e, kv)| kv.iter().map(move |(k, v)| ((e.clone(), k.clone()), v.clone())))
        .collect()
}

fn counts<'a>(rows: impl Iterator<Item = &'a ClaimRow>) -> Vec<ValueCount> {
    let mut by_key: Vec<(String, ValueCount)> = Vec::new();
    for r in rows {
        match by_key.iter_mut().find(|(k, _)| *k == r.value_key) {
            Some((_, c)) => {
                c.count += 1;
                c.first_turn = c.first_turn.min(r.turn);
                c.last_turn = c.last_turn.max(r.turn);
            }
            None => by_key.push((
                r.value_key.clone(),
                ValueCount { value: r.value.clone(), count: 1, first_turn: r.turn, last_turn: r.turn },
            )),
        }
    }
    let mut out: Vec<ValueCount> = by_key.into_iter().map(|(_, c)| c).collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then(a.first_turn.cmp(&b.first_turn)));
    out
}

impl ClaimLedger {
    fn retracted_ids(&self) -> BTreeSet<u32> {
        self.rows
            .iter()
            .filter(|r| r.kind == RowKind::Retract)
            .filter_map(|r| r.target)
            .collect()
    }

    /// 有効な行 = 取り下げられていない claim。
    pub fn valid_rows(&self) -> Vec<&ClaimRow> {
        let gone = self.retracted_ids();
        self.rows
            .iter()
            .filter(|r| r.kind == RowKind::Claim && !gone.contains(&r.id))
            .collect()
    }

    fn next_id(&self) -> u32 {
        self.rows.iter().map(|r| r.id).max().map_or(1, |m| m + 1)
    }

    /// 墓標を追記する。物理削除の口は無い (Q3)。
    pub fn retract(&mut self, id: u32, turn: u32) -> Result<(), RetractError> {
        let row = self.rows.iter().find(|r| r.id == id).ok_or(RetractError::NotFound)?;
        if row.kind != RowKind::Claim {
            return Err(RetractError::NotAClaim);
        }
        if self.retracted_ids().contains(&id) {
            return Err(RetractError::AlreadyRetracted);
        }
        let next = self.next_id();
        self.rows.push(ClaimRow {
            id: next,
            turn,
            kind: RowKind::Retract,
            target: Some(id),
            grade: Grade::User,
            ..Default::default()
        });
        Ok(())
    }

    pub fn totals(&self) -> ClaimTotals {
        ClaimTotals {
            valid_rows: self.valid_rows().len() as u32,
            extracted_turns: self.extracted_turns,
            failed_turns: self.failed_turns.len() as u32,
            quarantined: self.quarantined,
            quarantine_alert_turn: self.quarantine_alert_turn,
        }
    }

    /// 呼び方の表 (有効な行だけ、話し手 × 相手ごとに値の回数)。
    pub fn calling_table(&self) -> Vec<CallingRow> {
        let valid = self.valid_rows();
        let mut keys: Vec<(&str, &str)> = Vec::new();
        for r in valid.iter().filter(|r| r.predicate == CALLING) {
            let k = (r.subject.as_str(), r.qualifier.as_str());
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
        keys.into_iter()
            .map(|(s, q)| CallingRow {
                speaker: s.to_string(),
                target: q.to_string(),
                values: counts(
                    valid
                        .iter()
                        .copied()
                        .filter(|r| r.predicate == CALLING && r.subject == s && r.qualifier == q),
                ),
            })
            .collect()
    }

    /// 受理ターン 1 回分を台帳に入れ、それまでの有効な行と照合して棚に分ける (決定論)。
    ///
    /// `extracted` は抽出器の応答を [`parse_response`] で読んだ行 (失敗は `Err`)。行はターン内の
    /// 順に 1 つずつ照合する (同じターンで先に出た値も照合の相手になる)。
    pub fn record_turn(
        &mut self,
        turn: u32,
        extracted: Result<Vec<serde_json::Value>, String>,
        v: &ClaimVocab,
        authored: &BTreeMap<(String, String), String>,
    ) -> TurnClaims {
        let mut out = TurnClaims::default();
        let raws = match extracted {
            Ok(r) => r,
            Err(e) => {
                self.failed_turns.push(turn);
                out.failed = Some(e);
                return out;
            }
        };
        self.extracted_turns += 1;
        let retracted = self.retracted_ids();
        for raw in raws {
            let c = match entrance(&raw, v) {
                Entrance::Accepted(c) => c,
                Entrance::Quarantined(reason) => {
                    out.quarantined.push(Setaside { reason, raw });
                    continue;
                }
                Entrance::Rejected(reason) => {
                    out.rejected.push(Setaside { reason, raw });
                    continue;
                }
            };
            if c.comparable {
                self.compare(&c, v, authored, &retracted, &mut out);
            }
            let id = self.next_id();
            self.rows.push(ClaimRow {
                id,
                turn,
                kind: RowKind::Claim,
                target: None,
                subject: c.subject,
                predicate: c.predicate,
                qualifier: c.qualifier,
                value: c.value,
                value_key: c.value_key,
                grade: Grade::Improvised,
                change: c.change,
            });
            out.accepted += 1;
        }
        self.quarantined += out.quarantined.len() as u32;
        if self.quarantine_alert_turn.is_none() && self.quarantine_over_limit() {
            self.quarantine_alert_turn = Some(turn);
            out.alert_raised = true;
        }
        out
    }

    /// 隔離が 10 件以上かつ 隔離 / (受理 + 隔離) > 0.2。
    fn quarantine_over_limit(&self) -> bool {
        let accepted = self.rows.iter().filter(|r| r.kind == RowKind::Claim).count() as u64;
        let q = u64::from(self.quarantined);
        q >= u64::from(QUARANTINE_ALERT_MIN) && q * 5 > accepted + q
    }

    fn compare(
        &self,
        c: &NewClaim,
        v: &ClaimVocab,
        authored: &BTreeMap<(String, String), String>,
        retracted: &BTreeSet<u32>,
        out: &mut TurnClaims,
    ) {
        let key = (c.subject.as_str(), c.predicate.as_str(), c.qualifier.as_str());
        let prior: Vec<&ClaimRow> = self
            .rows
            .iter()
            .filter(|r| r.kind == RowKind::Claim && !retracted.contains(&r.id) && r.key() == key)
            .collect();
        let seen_before = prior.iter().any(|r| r.value_key == c.value_key);

        if c.predicate == CALLING {
            // 呼び方は「揺れの記録」の棚 (Q6): 矛盾の候補にしない・畳まない。
            if !prior.is_empty() && !seen_before {
                out.calling.push(CallingDrift {
                    speaker: c.subject.clone(),
                    target: c.qualifier.clone(),
                    value: c.value.clone(),
                    prior: counts(prior.iter().copied()),
                });
            }
        } else {
            let reappeared_from = (!seen_before)
                .then(|| {
                    self.rows.iter().find(|r| {
                        r.kind == RowKind::Claim
                            && retracted.contains(&r.id)
                            && r.key() == key
                            && r.value_key == c.value_key
                    })
                })
                .flatten();
            let last = prior.iter().max_by_key(|r| (r.turn, r.id));
            let (prev, reappeared) = match (reappeared_from, last) {
                (Some(r), _) => (Some(r.clone()), true),
                (None, Some(l)) if l.value_key != c.value_key => (Some((*l).clone()), false),
                _ => (None, false),
            };
            if let Some(prev) = prev {
                let h = hint(&prev.value, &c.value);
                out.candidates.push(Candidate {
                    subject: c.subject.clone(),
                    predicate: c.predicate.clone(),
                    qualifier: c.qualifier.clone(),
                    prev_value: prev.value.clone(),
                    prev_turn: prev.turn,
                    value: c.value.clone(),
                    reappeared,
                    hint: h,
                    folded: !reappeared && folds(&c.predicate, h, &prev.value, &c.value),
                });
            }
        }

        // 作者の設定との食い違い: 同じ値を言い直すたびには出さない (その値の初出だけ)。
        if c.qualifier.is_empty() && !seen_before {
            if let Some(a) = authored.get(&(c.subject.clone(), c.predicate.clone())) {
                let same_person = v
                    .person(a)
                    .is_some_and(|pa| Some(&pa) == v.person(&c.value).as_ref() || pa == c.value_key);
                if normalize(a) != c.value_key && !same_person {
                    out.authored.push(AuthoredMismatch {
                        subject: c.subject.clone(),
                        predicate: c.predicate.clone(),
                        authored_value: a.clone(),
                        value: c.value.clone(),
                        hint: hint(a, &c.value),
                    });
                }
            }
        }
    }
}

// --- 抽出器 -------------------------------------------------------------------

/// 抽出の指示 (system + user)。Phase 0 の `build_prompt` の移植で、台詞の書式の 1 文だけ足した
/// (入力が会話ログでなく `plain_for_gm` になったため)。**変えたら測り直す。**
pub fn extraction_messages(narration: &str, v: &ClaimVocab, turn: u32) -> Vec<llm_client::ChatMessage> {
    let note = |id: &str| v.notes.get(id).map(|n| format!(" — {n}")).unwrap_or_default();
    let people = if v.characters.is_empty() {
        "- （なし）".to_string()
    } else {
        v.characters
            .iter()
            .map(|(id, name)| {
                let name = if name.is_empty() { "名前の記載なし" } else { name };
                format!("- {id}（{name}）{}", note(id))
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let places = if v.locations.is_empty() {
        "- （なし）".to_string()
    } else {
        v.locations
            .iter()
            .map(|(id, name)| format!("- {id}（{}）", if name.is_empty() { id } else { name }))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let preds = PREDICATES
        .iter()
        .map(|(p, qualified, _)| {
            if *qualified {
                let h = QUALIFIER_HINTS.iter().find(|(k, _)| k == p).map_or("必須", |(_, h)| h);
                format!("- {p} — 修飾: {h}")
            } else {
                format!("- {p}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let attrs: Vec<&String> = v
        .attr_keys
        .iter()
        .filter(|k| !PREDICATES.iter().any(|(p, _, _)| p == k))
        .collect();
    let attr_section = if attrs.is_empty() {
        String::new()
    } else {
        format!(
            "\n\nこの物語で宣言された属性（意味が重なるときは上の語彙より優先してこのキーを使う）:\n{}",
            attrs.iter().map(|k| format!("- {k}")).collect::<Vec<_>>().join("\n")
        )
    };
    let player = if v.player_name.is_empty() { "名前の記載なし" } else { &v.player_name };
    let system = format!(
        r#"あなたは TRPG のプレイ記録から「設定」を抜き出す記録係です。物語の続きは書きません。

抜き出すのは、人物や場所について、渡された文章が事実として述べている設定だけです。
抜き出さないもの: その場の行動・その場の感情・会話の流れ・推測・仮定・嘘だと分かる発言・比喩・文章に無いことの補い。

出力は JSON のオブジェクト 1 つだけです。説明の文は書きません。
{{"claims": [{{"subject": "...", "subject_kind": "person", "predicate": "...", "qualifier": "", "value": "...", "change": false}}]}}
設定が無ければ {{"claims": []}}。

- subject: 下の人物か場所の id。主人公は "player"。一覧に無い人物は文章中の名前をそのまま書く
  文章は一覧の人物を別の呼び方（姓・下の名前・愛称）で呼ぶことがある。説明から同じ人物と分かるなら id を書く
  台詞は `名前 (id):「…」` の形で書かれ、その id の人物の発言である
- subject_kind: 人物なら "person"、場所なら "place"、それ以外は "other"
- predicate: 下の語彙のどれかを一字一句そのまま。語彙に無い種類の設定は書かない
- qualifier: 語彙に「修飾」とあるものだけ書く。それ以外は ""。修飾が人物（相手）のときも subject と同じく id で書く
- value: 値を短く、文章の言葉で
- change: この文章の中で値が変わった（引っ越した・改名した・関係が変わった など）と書かれているときだけ true

人物（主人公は player = {player}{pnote}）:
{people}

場所:
{places}

語彙:
{preds}{attr_section}"#,
        pnote = note(PLAYER),
    );
    let user = format!("ターン {turn} の語り:\n\n{narration}");
    vec![llm_client::ChatMessage::system(system), llm_client::ChatMessage::user(user)]
}

/// 抽出器の応答から `claims` の配列を読む (フェンスと前後の文を許す)。
///
/// **形の違う JSON (`{"facts": []}`) は失敗** — 中の配列を拾って「設定なし」と読むと、未抽出が
/// 0 件として数えられる (Phase 0 で見つけた穴)。
pub fn parse_response(content: &str) -> Result<Vec<serde_json::Value>, String> {
    let content = llm_client::strip_reasoning_blocks(content);
    let content = content.trim();
    let mut candidates: Vec<&str> = vec![content];
    let mut rest = content;
    while let Some(i) = rest.find("```") {
        let after = &rest[i + 3..];
        let after = after.strip_prefix("json").unwrap_or(after);
        match after.find("```") {
            Some(j) => {
                candidates.push(after[..j].trim());
                rest = &after[j + 3..];
            }
            None => break,
        }
    }
    for (open, close) in [('{', '}'), ('[', ']')] {
        if let (Some(i), Some(j)) = (content.find(open), content.rfind(close)) {
            if j > i {
                candidates.push(&content[i..=j]);
            }
        }
    }
    for c in candidates {
        match serde_json::from_str::<serde_json::Value>(c) {
            Ok(serde_json::Value::Object(map)) => {
                return match map.get("claims") {
                    Some(serde_json::Value::Array(a)) => Ok(a.clone()),
                    _ => Err(format!("claims の配列が無い: {}", head(c))),
                };
            }
            Ok(serde_json::Value::Array(a)) => return Ok(a),
            _ => continue,
        }
    }
    Err(format!("JSON の claims を読めない: {}", head(content)))
}

fn head(s: &str) -> String {
    s.chars().take(120).collect()
}

/// 抽出器。[`crate::consistency::ConsistencyChecker`] と同型の依存性逆転 — 実装は `LlmClient`、
/// テストは fake。
#[allow(async_fn_in_trait)] // 本 crate と app からしか使わない
pub trait ClaimExtractor {
    async fn complete(&self, messages: Vec<llm_client::ChatMessage>) -> Result<String, HarnessError>;
}

impl ClaimExtractor for llm_client::LlmClient {
    async fn complete(&self, messages: Vec<llm_client::ChatMessage>) -> Result<String, HarnessError> {
        let secs = EXTRACT_TIMEOUT_SECS;
        tokio::time::timeout(std::time::Duration::from_secs(secs), self.generate(messages))
            .await
            .map_err(|_| HarnessError::Extract(format!("タイムアウト ({secs} 秒)")))?
            .map_err(|e| HarnessError::Extract(e.to_string()))
    }
}

/// 受理ターンの語りから行の候補を抜き出す。**語りが空なら呼ばない** (ビートだけのターン)。
/// 失敗は `Err(理由)` で返し、呼び出し側は [`ClaimLedger::record_turn`] に渡して未抽出に数える。
pub async fn extract_turn<E: ClaimExtractor>(
    extractor: &E,
    narration: &str,
    v: &ClaimVocab,
    turn: u32,
) -> Result<Vec<serde_json::Value>, String> {
    if narration.trim().is_empty() {
        return Ok(Vec::new());
    }
    let content = extractor
        .complete(extraction_messages(narration, v, turn))
        .await
        .map_err(|e| e.to_string())?;
    parse_response(&content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn vocab() -> ClaimVocab {
        ClaimVocab {
            characters: BTreeMap::from([
                ("shizuku".to_string(), "雫".to_string()),
                ("genzo".to_string(), "源蔵".to_string()),
            ]),
            player_name: "坂上".into(),
            locations: BTreeMap::from([
                ("inn".to_string(), "宿屋".to_string()),
                ("beach".to_string(), "砂浜".to_string()),
            ]),
            attr_keys: BTreeSet::from(["職業".to_string(), "年齢".to_string()]),
            notes: BTreeMap::new(),
        }
    }

    fn raw(subject: &str, predicate: &str, qualifier: &str, value: &str) -> serde_json::Value {
        json!({"subject": subject, "subject_kind": "person", "predicate": predicate,
               "qualifier": qualifier, "value": value, "change": false})
    }

    fn accepted(r: serde_json::Value) -> NewClaim {
        match entrance(&r, &vocab()) {
            Entrance::Accepted(c) => c,
            other => panic!("受理されない: {other:?} ({r})"),
        }
    }

    /// 1 ターンずつ台帳に入れる (作者の値なし)。
    fn feed(ledger: &mut ClaimLedger, turn: u32, rows: Vec<serde_json::Value>) -> TurnClaims {
        ledger.record_turn(turn, Ok(rows), &vocab(), &BTreeMap::new())
    }

    #[test]
    fn normalize_is_nfkc_without_spaces_and_period() {
        assert_eq!(normalize(" 大阪 。"), normalize("大阪"));
        assert_eq!(normalize("ＡＢＣ"), "abc");
        assert_eq!(normalize("東 京"), "東京");
    }

    #[test]
    fn subjects_resolve_to_ids_player_places_and_improvised_people() {
        let v = vocab();
        let p = SubjectKind::Person;
        assert_eq!(v.resolve("shizuku", p).as_deref(), Some("shizuku"));
        assert_eq!(v.resolve("雫ちゃん", p).as_deref(), Some("shizuku"), "敬称を剥ぐ");
        for a in ["player", "主人公", "坂上", "坂上さん"] {
            assert_eq!(v.resolve(a, p).as_deref(), Some("player"), "{a}");
        }
        assert_eq!(v.resolve("宿屋", SubjectKind::Place).as_deref(), Some("@inn"));
        assert_eq!(v.resolve("ミナさん", p).as_deref(), Some("~ミナ"), "即興の人物は ~ の名前空間");
        assert_eq!(v.resolve("灯台", SubjectKind::Place), None, "人物でない未知は隔離");
        assert_eq!(v.resolve("  ", p), None);
    }

    #[test]
    fn entrance_accepts_quarantines_and_rejects() {
        let v = vocab();
        let c = accepted(raw("雫", "住まい", "", "大阪"));
        assert_eq!((c.subject.as_str(), c.predicate.as_str(), c.value_key.as_str()), ("shizuku", "住まい", "大阪"));
        assert_eq!(accepted(raw("源蔵", "職業", "", "宿屋の主人")).predicate, "職業", "属性のキーも述語");

        assert_eq!(entrance(&raw("雫", "口癖", "", "だよね"), &v), Entrance::Quarantined("predicate_out_of_vocab"));
        assert_eq!(entrance(&raw("player", "家族", "", "雫"), &v), Entrance::Quarantined("qualifier_missing"));
        let place = json!({"subject": "灯台", "subject_kind": "place", "predicate": "外見", "qualifier": "色", "value": "白"});
        assert_eq!(entrance(&place, &v), Entrance::Quarantined("subject_unresolved"));

        for bad in [
            json!("文字列"),
            json!({"subject": "雫", "predicate": "住まい"}),
            json!({"subject": 5, "predicate": "住まい", "value": "大阪"}),
            json!({"subject": "雫", "predicate": "住まい", "value": ""}),
            json!({"subject": "雫", "predicate": "住まい", "value": true}),
        ] {
            assert!(matches!(entrance(&bad, &v), Entrance::Rejected(_)), "{bad}");
        }
        let n = json!({"subject": "雫", "subject_kind": "person", "predicate": "年齢", "value": 17});
        assert!(matches!(entrance(&n, &v), Entrance::Accepted(c) if c.value_key == "17"));
    }

    /// 呼び方・関係・約束の相手と家族の値は人物 — 書き方が違っても同じ鍵・同じ値になる。
    #[test]
    fn person_qualifiers_and_family_values_resolve_like_subjects() {
        let a = accepted(raw("雫", "呼び方", "坂上さん", "お兄ちゃん"));
        let b = accepted(raw("雫", "呼び方", "player", "兄さん"));
        assert_eq!((a.qualifier.as_str(), b.qualifier.as_str()), ("player", "player"));
        assert_eq!(accepted(raw("player", "約束", "宿屋の主人", "秘密")).qualifier, "~宿屋の主人");
        let f1 = accepted(raw("~星華", "家族", "母", "雫ちゃん"));
        let f2 = accepted(raw("~星華", "家族", "母", "shizuku"));
        assert_eq!((f1.value_key.as_str(), f2.value_key.as_str()), ("shizuku", "shizuku"));
        assert_eq!(accepted(raw("雫", "外見", " 髪 ", "黒")).qualifier, "髪", "人物でない修飾は正規化だけ");
    }

    #[test]
    fn hints_containment_omission_reorder_and_numerals() {
        assert_eq!(hint("透き通った碧眼", "碧眼"), Some(Hint::Containment));
        assert_eq!(hint("編み込まれた黄金の髪", "編み込まれた髪"), Some(Hint::Omission));
        assert_eq!(hint("金髪を編み込んだ", "編み込んだ金髪"), Some(Hint::Reorder));
        assert_eq!(hint("一九歳", "19歳(成人)"), Some(Hint::Containment));
        assert_eq!(hint("二十歳", "20歳"), Some(Hint::Containment));
        assert_eq!(hint("十九", "19"), Some(Hint::Containment));
        assert_eq!(hint("一九歳", "21歳"), None);
        assert_eq!(hint("アラン様", "アランさん"), None);
        assert_eq!(hint("公爵様", "レオン様"), None);
        assert_eq!(hint("大阪", "京都"), None);
        assert_eq!(hint("赤い髪", "髪い赤"), None, "語順は 4 字以上");
    }

    /// 印は意味の一致を言わない。畳むのは外見・印あり・保護語の並びが同じ、の 3 つ全部のときだけ。
    #[test]
    fn folding_needs_appearance_a_hint_and_the_same_protected_words() {
        assert!(folds("外見", hint("氷のように透き通った碧眼", "碧眼"), "氷のように透き通った碧眼", "碧眼"));
        assert!(folds("外見", hint("金髪を編み込んだ", "編み込んだ金髪"), "金髪を編み込んだ", "編み込んだ金髪"));
        // 色が入れ替わる語順は畳まない (字の集合は同じ)。
        let (a, b) = ("銀の左目と金の右目", "金の左目と銀の右目");
        assert_eq!(hint(a, b), Some(Hint::Reorder));
        assert!(!folds("外見", hint(a, b), a, b));
        // 色が落ちた省略は畳まない。
        let (a, b) = ("編み込まれた黄金の髪", "編み込まれた髪");
        assert!(!folds("外見", hint(a, b), a, b));
        // 否定が足された包含は畳まない。
        let (a, b) = ("金髪を編み込んだ", "金髪を編み込んだのではない");
        assert_eq!(hint(a, b), Some(Hint::Containment));
        assert!(!folds("外見", hint(a, b), a, b));
        // 外見以外は印があっても畳まない (マルタの本物の矛盾に「包含」が付いた)。
        assert!(!folds("呼び方", hint("アランさん", "アラン"), "アランさん", "アラン"));
        assert!(!folds("身分", hint("公爵家の令嬢", "公爵令嬢"), "公爵家の令嬢", "公爵令嬢"));
        // 印が無ければ畳まない。
        assert!(!folds("外見", hint("碧眼", "黒い瞳"), "碧眼", "黒い瞳"));
    }

    #[test]
    fn protected_tokens_keep_colors_sides_numbers_and_negation_in_order() {
        assert_eq!(protected_tokens("銀の左目と金の右目"), vec!["銀", "左", "金", "右"]);
        assert_eq!(protected_tokens("一九歳"), vec!["19"]);
        assert_eq!(protected_tokens("長くない髪"), vec!["ない"]);
    }

    /// 呼び方は「揺れの記録」の棚 — 矛盾の候補には入れず、新しい値が出たターンにそれまでの回数を添える。
    #[test]
    fn calling_drift_is_its_own_shelf_with_prior_counts() {
        let mut l = ClaimLedger::default();
        for t in [5, 9, 18] {
            assert!(feed(&mut l, t, vec![raw("雫", "呼び方", "player", "アランさん")]).calling.is_empty());
        }
        let r = feed(&mut l, 24, vec![raw("雫", "呼び方", "player", "アラン")]);
        assert!(r.candidates.is_empty(), "呼び方は矛盾の候補に入れない");
        assert_eq!(r.calling.len(), 1);
        let d = &r.calling[0];
        assert_eq!((d.speaker.as_str(), d.target.as_str(), d.value.as_str()), ("shizuku", "player", "アラン"));
        assert_eq!(d.prior, vec![ValueCount { value: "アランさん".into(), count: 3, first_turn: 5, last_turn: 18 }]);
        // 既出の値に戻っても揺れの棚には出ない (新しい値だけ)。表に回数が積もる。
        assert!(feed(&mut l, 30, vec![raw("雫", "呼び方", "player", "アランさん")]).calling.is_empty());
        let table = l.calling_table();
        assert_eq!(table.len(), 1);
        assert_eq!(table[0].values[0].count, 4);
        assert_eq!(table[0].values[1].value, "アラン");
        // 相手が違えば別の組 (最初の値は揺れではない)。
        assert!(feed(&mut l, 31, vec![raw("雫", "呼び方", "源蔵", "おじいちゃん")]).calling.is_empty());
    }

    #[test]
    fn candidate_on_same_key_with_a_different_value() {
        let mut l = ClaimLedger::default();
        assert!(feed(&mut l, 3, vec![raw("雫", "住まい", "", "大阪")]).candidates.is_empty());
        assert!(feed(&mut l, 9, vec![raw("雫", "住まい", "", "大阪 。")]).candidates.is_empty(), "同じ値の言い直し");
        let r = feed(&mut l, 10, vec![raw("雫", "住まい", "", "京都")]);
        assert_eq!(r.candidates.len(), 1);
        let c = &r.candidates[0];
        assert_eq!((c.prev_value.as_str(), c.prev_turn, c.value.as_str()), ("大阪 。", 9, "京都"), "直前の有効な行と比べ、書き方はそのまま見せる");
        assert!(!c.reappeared && !c.folded);
        // 往復は 2 件目 (直前の有効な値と比べる)。
        assert_eq!(feed(&mut l, 11, vec![raw("雫", "住まい", "", "大阪")]).candidates.len(), 1);
        // 記録だけの述語と、鍵 (subject・修飾) の違いはぶつからない。
        assert!(feed(&mut l, 12, vec![raw("雫", "過去の出来事", "幼少期", "犬に噛まれた")]).candidates.is_empty());
        assert!(feed(&mut l, 13, vec![raw("雫", "過去の出来事", "幼少期", "猫を拾った")]).candidates.is_empty());
        assert!(feed(&mut l, 14, vec![raw("雫", "外見", "髪", "黒"), raw("雫", "外見", "目", "青")]).candidates.is_empty());
        // 同じターンの中で先に出た値も照合の相手になる。
        let same_turn = feed(&mut l, 15, vec![raw("源蔵", "出身", "", "秋田"), raw("源蔵", "出身", "", "青森")]);
        assert_eq!(same_turn.candidates.len(), 1);
    }

    #[test]
    fn appearance_paraphrase_is_folded_but_still_reported() {
        let mut l = ClaimLedger::default();
        feed(&mut l, 1, vec![raw("雫", "外見", "目", "透き通った碧眼")]);
        let r = feed(&mut l, 3, vec![raw("雫", "外見", "目", "碧眼")]);
        assert_eq!(r.candidates.len(), 1, "畳んでも消さない");
        assert!(r.candidates[0].folded);
        assert_eq!(r.candidates[0].hint, Some(Hint::Containment));
        let r2 = feed(&mut l, 4, vec![raw("雫", "外見", "目", "黒い瞳")]);
        assert!(!r2.candidates[0].folded, "印の無い値の違いは開く");
    }

    /// 取り下げは墓標。取り下げた行は照合の相手から外れ、同じ値がもう一度出たら候補に出す。
    #[test]
    fn retract_is_a_tombstone_and_reappearance_is_a_candidate() {
        let mut l = ClaimLedger::default();
        feed(&mut l, 1, vec![raw("雫", "出身", "", "大阪")]);
        let id = l.rows[0].id;
        l.retract(id, 2).expect("取り下げ");
        assert_eq!(l.rows.len(), 2, "消さずに墓標を足す");
        assert_eq!(l.rows[1].kind, RowKind::Retract);
        assert_eq!(l.rows[1].target, Some(id));
        assert_eq!(l.rows[1].grade, Grade::User);
        assert!(l.valid_rows().is_empty());
        assert_eq!(l.retract(id, 2), Err(RetractError::AlreadyRetracted));
        assert_eq!(l.retract(l.rows[1].id, 2), Err(RetractError::NotAClaim));
        assert_eq!(l.retract(99, 2), Err(RetractError::NotFound));

        // 取り下げた後の新しい値は、照合の相手が無いので候補にならない。
        assert!(feed(&mut l, 3, vec![raw("雫", "出身", "", "京都")]).candidates.is_empty());
        // 取り下げた値の再出現は候補 (畳まない)。
        let r = feed(&mut l, 4, vec![raw("雫", "出身", "", "大阪")]);
        assert_eq!(r.candidates.len(), 1);
        assert!(r.candidates[0].reappeared);
        assert!(!r.candidates[0].folded);
    }

    #[test]
    fn authored_mismatch_resolves_people_and_fires_once_per_value() {
        let v = ClaimVocab {
            characters: BTreeMap::from([("ui".to_string(), "うい".to_string()), ("ruka".to_string(), "るか".to_string())]),
            attr_keys: BTreeSet::from(["姉妹".to_string(), "年齢".to_string()]),
            ..Default::default()
        };
        let authored = BTreeMap::from([
            (("ruka".to_string(), "姉妹".to_string()), "うい".to_string()),
            (("ruka".to_string(), "年齢".to_string()), "19歳（成人）".to_string()),
        ]);
        let mut l = ClaimLedger::default();
        let r = l.record_turn(3, Ok(vec![raw("るか", "姉妹", "", "ui")]), &v, &authored);
        assert!(r.authored.is_empty(), "作者の `うい` と抽出の `ui` は同じ人物");
        let r = l.record_turn(4, Ok(vec![raw("るか", "年齢", "", "一九歳")]), &v, &authored);
        assert_eq!(r.authored.len(), 1);
        assert_eq!(r.authored[0].hint, Some(Hint::Containment), "数の書き方の違いには印");
        let again = l.record_turn(5, Ok(vec![raw("るか", "年齢", "", "一九歳")]), &v, &authored);
        assert!(again.authored.is_empty(), "同じ値の言い直しでは毎ターン出さない");
    }

    #[test]
    fn failed_extraction_counts_as_an_unextracted_turn() {
        let mut l = ClaimLedger::default();
        let r = l.record_turn(7, Err("タイムアウト (60 秒)".into()), &vocab(), &BTreeMap::new());
        assert_eq!(r.failed.as_deref(), Some("タイムアウト (60 秒)"));
        assert!(r.is_notable());
        assert_eq!(l.failed_turns, vec![7]);
        assert_eq!(l.extracted_turns, 0);
        feed(&mut l, 8, vec![]);
        assert_eq!(l.totals().extracted_turns, 1);
        assert_eq!(l.totals().failed_turns, 1);
    }

    /// 隔離は台帳に入れず数えるだけ。10 件以上かつ 2 割超になった最初のターンを記録して知らせる。
    #[test]
    fn quarantine_alert_fires_once_past_ten_and_twenty_percent() {
        let mut l = ClaimLedger::default();
        let r = feed(&mut l, 1, (0..9).map(|_| raw("雫", "口癖", "", "だよね")).collect());
        assert_eq!(r.quarantined.len(), 9);
        assert!(l.rows.is_empty(), "隔離は台帳に入れない");
        assert!(!r.alert_raised, "10 件未満では知らせない");
        let r = feed(&mut l, 2, vec![raw("雫", "口癖", "", "だよね")]);
        assert!(r.alert_raised);
        assert_eq!(l.quarantine_alert_turn, Some(2));
        assert!(!feed(&mut l, 3, vec![raw("雫", "口癖", "", "だよね")]).alert_raised, "知らせるのは最初の 1 回");

        // 受理が多ければ 2 割を超えない。
        let mut ok = ClaimLedger::default();
        feed(&mut ok, 1, (0..50).map(|i| raw("雫", "住まい", "", &format!("町{i}"))).collect());
        let r = feed(&mut ok, 2, (0..10).map(|_| raw("雫", "口癖", "", "だよね")).collect());
        assert!(!r.alert_raised, "10 / 60 は 2 割以下");
    }

    #[test]
    fn parse_response_reads_claims_and_refuses_other_shapes() {
        let ok = parse_response("```json\n{\"claims\": [{\"subject\": \"雫\"}]}\n```").expect("フェンス");
        assert_eq!(ok.len(), 1);
        assert_eq!(parse_response("はい。{\"claims\": []} 以上").expect("前後の文").len(), 0);
        assert_eq!(parse_response("[{\"subject\": \"雫\"}]").expect("配列").len(), 1);
        assert!(parse_response("{\"facts\": []}").is_err(), "形の違う JSON を設定なしと読まない");
        assert!(parse_response("設定はありません").is_err());
        assert_eq!(parse_response("<think>…</think>{\"claims\": []}").expect("CoT を除く").len(), 0);
    }

    #[test]
    fn prompt_lists_people_vocabulary_attributes_and_the_dialogue_form() {
        let mut v = vocab();
        v.notes.insert("shizuku".into(), "宿屋の娘。".into());
        v.attr_keys.insert("クラス".into());
        let m = extraction_messages("雫 (shizuku):「おかえり」", &v, 12);
        let system = m[0].content.as_str();
        assert!(system.contains("- shizuku（雫） — 宿屋の娘。"));
        assert!(system.contains("- 呼び方 — 修飾: 相手 (誰をそう呼ぶか)"));
        assert!(system.contains("- inn（宿屋）"));
        assert!(system.contains("優先してこのキーを使う）:\n- クラス\n- 職業"), "語彙に無い属性だけを別の節に (年齢は語彙にある)");
        assert!(system.contains("`名前 (id):「…」`"));
        assert!(system.contains("player = 坂上"));
        assert!(m[1].content.as_str().starts_with("ターン 12 の語り:"));
    }

    /// 語りが空のターンは呼ばない。失敗は Err の文で返る (ターンを落とさない)。
    #[tokio::test]
    async fn extract_turn_skips_empty_narration_and_returns_failures_as_text() {
        struct Scripted(&'static str);
        impl ClaimExtractor for Scripted {
            async fn complete(&self, _m: Vec<llm_client::ChatMessage>) -> Result<String, HarnessError> {
                Ok(self.0.to_string())
            }
        }
        struct Broken;
        impl ClaimExtractor for Broken {
            async fn complete(&self, _m: Vec<llm_client::ChatMessage>) -> Result<String, HarnessError> {
                Err(HarnessError::Extract("402".into()))
            }
        }
        let v = vocab();
        assert_eq!(extract_turn(&Broken, "  ", &v, 1).await, Ok(vec![]), "語りが空なら呼ばない");
        assert!(extract_turn(&Broken, "雫は笑った。", &v, 1).await.unwrap_err().contains("402"));
        let rows = extract_turn(&Scripted(r#"{"claims": [{"subject": "雫"}]}"#), "雫は笑った。", &v, 1)
            .await
            .expect("読める");
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn vocab_from_scenario_uses_titles_profiles_and_attribute_keys() {
        let scenario: Scenario = serde_yaml::from_str(
            r#"
title: t
start: room
protagonist: { name: "坂上", profile: "17歳の  探偵役。" }
locations:
  room: { title: "書斎", description: d }
characters:
  akari: { name: "岬あかり", profile: "17歳。", attributes: { 関係: 孫娘 } }
goal: { kind: always }
"#,
        )
        .expect("scenario");
        let state = scenario.initial_state(1);
        let v = ClaimVocab::from_scenario(&scenario, &state);
        assert_eq!(v.characters["akari"], "岬あかり");
        assert_eq!(v.locations["room"], "書斎");
        assert_eq!(v.player_name, "坂上");
        assert_eq!(v.notes["player"], "17歳の 探偵役。");
        assert!(v.attr_keys.contains("関係"));
        assert_eq!(v.label("@room"), "書斎");
        assert_eq!(v.label("player"), "坂上");
        assert_eq!(v.label("~ミナ"), "ミナ");
        assert_eq!(authored_values(&state)[&("akari".to_string(), "関係".to_string())], "孫娘");
    }

    #[test]
    fn ledger_round_trips_through_serde_and_old_saves_default_empty() {
        let mut l = ClaimLedger::default();
        feed(&mut l, 1, vec![raw("雫", "出身", "", "大阪")]);
        l.retract(1, 2).unwrap();
        let y = serde_yaml::to_string(&l).unwrap();
        let back: ClaimLedger = serde_yaml::from_str(&y).unwrap();
        assert_eq!(back, l);
        let empty: ClaimLedger = serde_yaml::from_str("{}").unwrap();
        assert_eq!(empty, ClaimLedger::default());
    }
}
