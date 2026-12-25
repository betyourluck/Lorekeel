//! 却下理由を**構造化データ**として表現し、提示層で多言語にレンダリングする。
//!
//! エンジンは「なぜ却下したか」をコード (データ) で返す。日本語/英語などの文面は
//! **提示の関心**であってエンジンに焼かない ── i18n・トーン差し替え・テスト頑健化の土台。
//! ルール (所持/移動/gate の力学) はエンジンの普遍法則として残り、文面だけが言語層に分離する。

use crate::spine::Gate;
use crate::state::StateOp;
use serde::{Deserialize, Serialize};

/// レンダリング言語。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lang {
    Ja,
    En,
}

fn default_player() -> String {
    crate::PLAYER.to_string()
}

/// 却下の構造化理由。表示文字列は [`RejectReason::localize`] で言語ごとに生成する。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum RejectReason {
    /// 現在地がシナリオに存在しない (state 破損)。
    CurrentLocationMissing { location: String },
    // ItemAlreadyHeld は spec 09-B で撤去 — 既所持への add_item は却下でなく no-op 受理
    // (「念のための再拾得」で delta 全体が落ちる摩擦の除去。複製穴の守りは taken_items)。
    ItemNotHere { item: String },
    /// 取得条件が未達。`requirement` は満たすべき条件そのもの (#42: 「未達」とだけ言うと
    /// LLM が op クラスごと諦める回避学習に入る — 条件を明示して計画修正へ導く)。
    /// `unmet` は `requirement` のうち**現に false の葉条件**だけ (どれがダメかの名指し。
    /// バグか本当に未達かの切り分け材料)。旧セーブ互換のため serde default。
    ItemGateUnmet {
        item: String,
        requirement: Gate,
        #[serde(default)]
        unmet: Vec<Gate>,
        /// **自壊する束の名指し (2026-09-03)**: この gate はターン開始時には真だったが、同じ
        /// delta の先行 op (射影に仮適用済み) が壊した — その op を載せる。最初から未達なら None。
        /// 文面は「壊した op を消すか順序を入れ替えれば通る」と語る (#42 の規律)。旧セーブ互換で
        /// serde default。
        #[serde(default)]
        broken_by: Option<StateOp>,
    },
    /// 備え付けアイテム (`take: fixed`)。取得は不可だが、その場で使えることを LLM に説明する。
    ItemFixed { item: String },
    /// `take: once` のアイテムを既にこの場所から持ち去っている (再取得=複製の遮断)。
    ItemAlreadyTaken { item: String },
    /// `entity` がその物を持っていない (remove_item は主人公専用 / give_item は `from`)。
    /// `held_by` はその時点で実際に持っている者 — NPC が持つ物を主人公が `remove_item` で
    /// 使おうとした形 (#95 の隣) では「誰から give_item で戻せば通るか」を文面が名指せる。
    /// 2026-09-07 追加 (serde default = 旧形式も読める)。
    ItemNotHeld {
        item: String,
        #[serde(default = "default_player")]
        entity: String,
        #[serde(default)]
        held_by: Vec<String>,
    },
    /// 未宣言フラグ (幻フラグ)。`available` は LLM が set_flag してよい語彙
    /// (`Scenario::usable_flags` = allowed − authored 専権) — self-repair が一発で正しい名前に直せる。
    FlagNotAllowed {
        key: String,
        #[serde(default)]
        available: Vec<String>,
    },
    /// 宣言はあるが、トリガー・挑戦の帰結だけが書く**筋書き専権のフラグ** (#50) への set_flag。
    /// `FlagNotAllowed` (未宣言) と分けるのは、文面が「存在しない」と嘘をつかないため —
    /// E-2 (2026-12-02) で 3 モデルが専権フラグを立て直し続け、やり直しの 10 / 11 がこれだった。
    /// `available` は `FlagNotAllowed` と同じ語彙 (`usable_flags`)。
    FlagAuthoredOnly {
        key: String,
        #[serde(default)]
        available: Vec<String>,
    },
    /// フラグを立てる前提条件 (`flag_rules`) が未達。`requirement` は条件そのもの (#42)。
    /// `unmet` は現に false の葉条件だけ (どれがダメかの名指し)。
    FlagGateUnmet {
        key: String,
        requirement: Gate,
        #[serde(default)]
        unmet: Vec<Gate>,
        /// **自壊する束の名指し (2026-09-03)**: この gate はターン開始時には真だったが、同じ
        /// delta の先行 op (射影に仮適用済み) が壊した — その op を載せる。最初から未達なら None。
        /// 文面は「壊した op を消すか順序を入れ替えれば通る」と語る (#42 の規律)。旧セーブ互換で
        /// serde default。
        #[serde(default)]
        broken_by: Option<StateOp>,
    },
    NoExit { to: String },
    /// 出口の gate が未達。`requirement` は条件そのもの (#42 — 「未達」だけでは LLM が
    /// move を諦め、語りだけで移動した気になる回避学習の温床だった)。
    /// `unmet` は現に false の葉条件だけ (どれがダメかの名指し)。
    MoveGateUnmet {
        to: String,
        requirement: Gate,
        #[serde(default)]
        unmet: Vec<Gate>,
        /// **自壊する束の名指し (2026-09-03)**: この gate はターン開始時には真だったが、同じ
        /// delta の先行 op (射影に仮適用済み) が壊した — その op を載せる。最初から未達なら None。
        /// 文面は「壊した op を消すか順序を入れ替えれば通る」と語る (#42 の規律)。旧セーブ互換で
        /// serde default。
        #[serde(default)]
        broken_by: Option<StateOp>,
    },
    DiceSidesInvalid,
    UnknownStat { entity: String, key: String },
    DivideByZero { key: String },
    /// このデルタは `entity` の硬い禁忌 (taboo) を破る (Phase B)。
    TabooViolated { entity: String },
    /// 能力の付与 (grant_skill) は LLM が提案できない (authored トリガーの専権)。メアリー・スー遮断。
    SkillGrantNotAllowed { entity: String, skill: String },
    /// 文字列属性の書き換え (set_attribute) は LLM が提案できない (authored トリガーの専権)。
    /// クラス/種族 等の捏造遮断 (SkillGrantNotAllowed と同型)。
    AttributeSetNotAllowed { entity: String, key: String },
    /// ターンの刻み (record_turn) は LLM が提案できない (authored トリガーの専権)。
    /// タイマー詐称遮断 (SkillGrantNotAllowed と同型)。
    TurnRecordNotAllowed { entity: String, key: String },
    /// 登場/退場 (set_presence) は LLM が提案できない (authored トリガーの専権)。
    /// キャラ勝手登場の捏造遮断 (SkillGrantNotAllowed と同型)。
    PresenceSetNotAllowed { entity: String },
    /// 可変量ダイス (roll_stat) は LLM が提案できない (authored 専権、spec 16)。
    /// ダメージ/SAN 減少の量の捏造遮断 (SkillGrantNotAllowed と同型)。
    StatRollNotAllowed { entity: String, key: String },
    /// 譲渡先がこのシナリオに存在しない entity (幻のキャラには渡せない)。
    UnknownEntity { entity: String },
    /// 投票の voter/target が生存していない (死者は投票できず、されもしない)。
    EntityNotAlive { entity: String },
    /// いまの局面では voter に投票権が無い (`vote_rules` のどれにも合致しない = デフォルト拒否)。
    VoteNotAllowed { voter: String },
    /// この盤面には投票の機構が宣言されていない (`vote_rules` が空)。投票の無いゲームへの
    /// cast_vote を「死者/局面」でなく**機構の不在**として名指し却下する — self-repair が
    /// 一発で cast_vote を落とせる (#31 同型の診断可能性、実プレイ #35)。
    VoteNotDeclared,
    /// spec 35: 主人公、または多人数で人が操作している仲間の台詞は GM が書けない
    /// (プレイヤーの台詞はプレイヤーのもの)。
    SpeakerControlled { speaker: String },
    /// spec 35: その場にいない人物の台詞。照合の範囲はターン開始時 ∪ 適用後の顔ぶれ。
    /// `present` は今いる人物 (何で書き直せば通るか = #42)。
    SpeakerNotPresent { speaker: String, present: Vec<String> },
    /// spec 35: 話者の表示名が 2 人以上に一致する (id で書き直させる)。
    AmbiguousSpeaker { label: String, candidates: Vec<String> },
    /// spec 35: 話者のラベルが登場人物に近い・名前を含むが一致しない (誤字・敬称つき)。
    /// 名もない人物として素通りさせると照合を抜けるので、候補の id で書き直させる。
    UnknownSpeaker { label: String, candidates: Vec<String> },
    /// spec 35 追補 (2026-12-25): 語りに読める本文が無い (空配列・空白だけ・本文が空の段だけ)。
    /// 受理すると、画面に何も出ないままターンだけが進む。
    EmptyNarration,
    /// 開票 (resolve_vote) は LLM が提案できない (authored トリガーの専権。開票結果の捏造遮断)。
    VoteResolveNotAllowed,
    /// このシナリオに宣言されていない challenge には挑めない (幻チャレンジ遮断)。
    UnknownChallenge { challenge: String },
    /// challenge の前提条件 (`requires` Gate) が未達で、まだ挑めない (挑戦の解禁待ち)。
    /// `requirement` は条件そのもの (#42)。`unmet` は現に false の葉条件だけ (どれがダメかの
    /// 名指し — 「フラグを満たしているのに却下される」がバグか本当に未達かを切り分ける)。
    ChallengeLocked {
        challenge: String,
        requirement: Gate,
        #[serde(default)]
        unmet: Vec<Gate>,
        /// **自壊する束の名指し (2026-09-03)**: この gate はターン開始時には真だったが、同じ
        /// delta の先行 op (射影に仮適用済み) が壊した — その op を載せる。最初から未達なら None。
        /// 文面は「壊した op を消すか順序を入れ替えれば通る」と語る (#42 の規律)。旧セーブ互換で
        /// serde default。
        #[serde(default)]
        broken_by: Option<StateOp>,
    },
    /// 同一ターンの挑戦回数が `ChallengeDef.max_per_turn` を超えた (2026-09-01)。
    /// **数えるのは (challenge, 主体) の組** — 同じ人が同じ挑戦を繰り返して authored 効果を
    /// 積み増すのを防ぐ。「次のターンにすれば通る」と言えるので、`requirement` 系と同じく
    /// **何をすれば通るかを語る** (#42 の規律)。
    ChallengeExhausted {
        challenge: String,
        entity: String,
        max: u32,
    },
    /// 宣言されていない contest への挑戦 (spec 18 Phase C)。
    UnknownContest { contest: String },
    /// requires gate 未達の contest (解禁前)。
    ContestLocked {
        contest: String,
        requirement: Gate,
        #[serde(default)]
        unmet: Vec<Gate>,
        /// **自壊する束の名指し (2026-09-03)**: この gate はターン開始時には真だったが、同じ
        /// delta の先行 op (射影に仮適用済み) が壊した — その op を載せる。最初から未達なら None。
        /// 文面は「壊した op を消すか順序を入れ替えれば通る」と語る (#42 の規律)。旧セーブ互換で
        /// serde default。
        #[serde(default)]
        broken_by: Option<StateOp>,
    },
    /// 対決の進行中に新しい対決/ターンを始めようとした (決着が先)。
    ContestInProgress,
}

// Gate を人間可読の条件文にする (却下理由用、Ja/En)。harness の `gate_brief` (prompt 用)
// と役割は同じだが、こちらは**却下理由の言語層** — self-repair する LLM が「何を満たせば
// 通るか」を読むための文。層が違うので複製を許容する (i18n はこちらだけが持つ)。
fn gate_ja(gate: &Gate) -> String {
    match gate {
        Gate::Always => "条件なし".to_string(),
        Gate::HasItem { entity, item } => format!("{entity} が「{item}」を所持していること"),
        Gate::FlagIs { key, value } => format!("フラグ「{key}」が {value} であること"),
        Gate::LocationIs { at } => format!("「{at}」にいること"),
        Gate::StatAtLeast { entity, key, value } => {
            format!("{entity} の「{key}」が {value} 以上であること")
        }
        Gate::StatAtMost { entity, key, value } => {
            format!("{entity} の「{key}」が {value} 以下であること")
        }
        Gate::HasSkill { entity, skill } => format!("{entity} が能力「{skill}」を持っていること"),
        Gate::AttributeIs { entity, key, value } => {
            format!("{entity} の「{key}」が「{value}」であること")
        }
        Gate::TurnsSince { entity, key, turns } => {
            format!("{entity} の「{key}」から {turns} ターン以上経つこと")
        }
        Gate::HasVoted { entity } => format!("{entity} が投票を済ませていること"),
        Gate::PresenceIs { entity, present } => {
            if *present {
                format!("{entity} がこの場にいること")
            } else {
                format!("{entity} がこの場にいないこと")
            }
        }
        Gate::All { of } => {
            let parts: Vec<String> = of.iter().map(gate_ja).collect();
            format!("すべて満たす({})", parts.join(" / "))
        }
        Gate::Any { of } => {
            let parts: Vec<String> = of.iter().map(gate_ja).collect();
            format!("いずれか満たす({})", parts.join(" / "))
        }
        Gate::Not { of } => format!("「{}」でないこと", gate_ja(of)),
    }
}

fn gate_en(gate: &Gate) -> String {
    match gate {
        Gate::Always => "no condition".to_string(),
        Gate::HasItem { entity, item } => format!("{entity} holds '{item}'"),
        Gate::FlagIs { key, value } => format!("flag '{key}' is {value}"),
        Gate::LocationIs { at } => format!("being at '{at}'"),
        Gate::StatAtLeast { entity, key, value } => {
            format!("{entity}'s '{key}' is at least {value}")
        }
        Gate::StatAtMost { entity, key, value } => {
            format!("{entity}'s '{key}' is at most {value}")
        }
        Gate::HasSkill { entity, skill } => format!("{entity} has the skill '{skill}'"),
        Gate::AttributeIs { entity, key, value } => {
            format!("{entity}'s '{key}' is '{value}'")
        }
        Gate::TurnsSince { entity, key, turns } => {
            format!("at least {turns} turns have passed since {entity}'s '{key}'")
        }
        Gate::HasVoted { entity } => format!("{entity} has cast a vote"),
        Gate::PresenceIs { entity, present } => {
            if *present {
                format!("{entity} is present here")
            } else {
                format!("{entity} is not present here")
            }
        }
        Gate::All { of } => {
            let parts: Vec<String> = of.iter().map(gate_en).collect();
            format!("all of ({})", parts.join(" / "))
        }
        Gate::Any { of } => {
            let parts: Vec<String> = of.iter().map(gate_en).collect();
            format!("any of ({})", parts.join(" / "))
        }
        Gate::Not { of } => format!("NOT ({})", gate_en(of)),
    }
}

/// 必要条件を描き、`All` の一部だけ未達なら**どの葉が false か**を名指しする。
/// 単一条件 (unmet == requirement) では冗長なので `requirement` だけ返す。
fn requirement_ja(requirement: &Gate, unmet: &[Gate]) -> String {
    // 単一葉の要件 (unmet == [requirement]) や未算出時は名指しても冗長なので要件だけ。
    let trivial = unmet.is_empty() || (unmet.len() == 1 && unmet[0] == *requirement);
    if trivial {
        gate_ja(requirement)
    } else {
        let parts: Vec<String> = unmet.iter().map(gate_ja).collect();
        format!("{}【未達: {}】", gate_ja(requirement), parts.join(" / "))
    }
}

fn requirement_en(requirement: &Gate, unmet: &[Gate]) -> String {
    let trivial = unmet.is_empty() || (unmet.len() == 1 && unmet[0] == *requirement);
    if trivial {
        gate_en(requirement)
    } else {
        let parts: Vec<String> = unmet.iter().map(gate_en).collect();
        format!("{} [unmet: {}]", gate_en(requirement), parts.join(" / "))
    }
}

/// op を 1 行に畳む (却下文面で先行 op を名指しする用)。`op: remove_item, item: 焼き魚` の形 —
/// LLM が書いた JSON と欄名が一致するので、どの op を消す/動かすかが一意に伝わる。
fn op_brief(op: &StateOp) -> String {
    serde_yaml::to_string(op)
        .map(|y| y.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(", "))
        .unwrap_or_else(|_| format!("{op:?}"))
}

/// 自壊する束の注記 (ja)。None なら空 = 本当に未達 (従来文面のまま)。
fn broken_ja(broken_by: &Option<StateOp>) -> String {
    match broken_by {
        None => String::new(),
        Some(op) => format!(
            " — ただし、この条件はターン開始時には満たされていた。この ops の先行 op〔{}〕がそれを壊している。その op を消すか、順序を入れ替えれば通る (挑戦や移動の帰結は筋書きが自動で行うので、同じ物への remove_item 等を自分で並べないこと)",
            op_brief(op)
        ),
    }
}

/// 自壊する束の注記 (en)。
fn broken_en(broken_by: &Option<StateOp>) -> String {
    match broken_by {
        None => String::new(),
        Some(op) => format!(
            " — note: this condition WAS met at the start of the turn; an earlier op in these ops [{}] broke it. Drop that op or reorder, and this will pass (a challenge's or move's consequences are applied by the script automatically, so do not add your own remove_item etc. for the same thing)",
            op_brief(op)
        ),
    }
}

impl RejectReason {
    /// 指定言語の表示文字列を生成する。新言語の追加はここに一手で閉じる。
    pub fn localize(&self, lang: Lang) -> String {
        match lang {
            Lang::Ja => self.ja(),
            Lang::En => self.en(),
        }
    }

    fn ja(&self) -> String {
        match self {
            RejectReason::CurrentLocationMissing { location } => {
                format!("現在地 '{location}' がシナリオに存在しない")
            }
            RejectReason::ItemNotHere { item } => format!("'{item}' はこの場所には存在しない"),
            RejectReason::ItemGateUnmet { item, requirement, unmet, broken_by } => {
                format!("'{item}' はまだ取得できない (必要: {}){}", requirement_ja(requirement, unmet), broken_ja(broken_by))
            }
            RejectReason::ItemFixed { item } => {
                format!("'{item}' は備え付けで持ち運べない (取得せず、その場で使える)")
            }
            RejectReason::ItemAlreadyTaken { item } => {
                format!("'{item}' は既にここから持ち去られていて、もう無い")
            }
            RejectReason::ItemNotHeld { item, entity, held_by } => {
                if held_by.is_empty() {
                    format!("{entity} は '{item}' を所持していないので手放せない")
                } else {
                    format!(
                        "{entity} は '{item}' を所持していない (持っているのは {})。使う・手放すなら、先に give_item (from: {}, to: {entity}) で {entity} の手に渡してから remove_item を並べれば通る",
                        held_by.join(", "),
                        held_by[0]
                    )
                }
            }
            RejectReason::FlagNotAllowed { key, available } => {
                if available.is_empty() {
                    format!("フラグ '{key}' は存在しない (このシナリオに set_flag できるフラグは無い)")
                } else {
                    format!("フラグ '{key}' は存在しない (使えるフラグ: {})", available.join(", "))
                }
            }
            RejectReason::FlagAuthoredOnly { key, available } => {
                let usable = if available.is_empty() {
                    "このシナリオにあなたが set_flag できるフラグは無い".to_string()
                } else {
                    format!("あなたが立てられるフラグ: {}", available.join(", "))
                };
                format!("フラグ '{key}' は筋書きの出来事 (トリガーや挑戦の帰結) だけが書く専権フラグなので、あなたは true にも false にも set_flag できない (その出来事が起きればエンジンが記録する。この set_flag を外せ。{usable})")
            }
            RejectReason::FlagGateUnmet { key, requirement, unmet, broken_by } => {
                format!("フラグ '{key}' はまだ立てられない (必要: {}){}", requirement_ja(requirement, unmet), broken_ja(broken_by))
            }
            RejectReason::NoExit { to } => format!("'{to}' への出口は存在しない"),
            RejectReason::MoveGateUnmet { to, requirement, unmet, broken_by } => {
                format!(
                    "'{to}' へはまだ移動できない (必要: {}。満たせば move は通る — 語りだけで移動した事にしないこと){}",
                    requirement_ja(requirement, unmet),
                    broken_ja(broken_by)
                )
            }
            RejectReason::DiceSidesInvalid => "ダイスの面数は1以上でなければならない".to_string(),
            RejectReason::UnknownStat { entity, key } => {
                format!("{entity} は stat '{key}' を持っていない (NPC の数値なら entity にその NPC を指定すること)")
            }
            RejectReason::DivideByZero { key } => format!("stat '{key}' をゼロで割ることはできない"),
            RejectReason::TabooViolated { entity } => {
                format!("その行動は {entity} の禁忌に反する")
            }
            RejectReason::SkillGrantNotAllowed { entity, skill } => {
                format!("{entity} は能力 '{skill}' をその場で開花できない (能力は筋書きの出来事でのみ目覚める)")
            }
            RejectReason::AttributeSetNotAllowed { entity, key } => {
                format!("{entity} の '{key}' をその場で書き換えられない (属性は筋書きの出来事でのみ変わる)")
            }
            RejectReason::TurnRecordNotAllowed { entity, key } => {
                format!("{entity} の '{key}' にターンを刻めない (時の記録は筋書きの出来事でのみ起きる)")
            }
            RejectReason::PresenceSetNotAllowed { entity } => {
                format!("{entity} をその場で登場/退場させられない (登場は筋書きの出来事でのみ起きる)")
            }
            RejectReason::StatRollNotAllowed { entity, key } => {
                format!("{entity} の '{key}' をダイスで増減させられない (変化量のダイスは筋書きの出来事でのみ振られる。判定は check/check_under か挑戦で行え)")
            }
            RejectReason::UnknownEntity { entity } => {
                format!("'{entity}' はこのシナリオに存在しないので渡せない")
            }
            RejectReason::EntityNotAlive { entity } => {
                format!("{entity} は既に生存していない (死者は投票できず、投票の対象にもならない)")
            }
            RejectReason::VoteNotAllowed { voter } => {
                format!("いまは {voter} が投票できる局面ではない (投票のフェーズと投票権を確認せよ)")
            }
            RejectReason::SpeakerControlled { speaker } => {
                format!("{speaker} の台詞は書けない (主人公と、プレイヤーが操作している仲間の台詞はプレイヤー自身が書く。その段を消し、反応は地の文で描け)")
            }
            RejectReason::SpeakerNotPresent { speaker, present } => {
                let here = if present.is_empty() { "誰もいない".to_string() } else { present.join(", ") };
                format!("{speaker} はこの場にいないので台詞を話せない (いまこの場にいる: {here}。台詞はこの中の人物の id で書け。電話越しなど、この場にいない相手の言葉を伝えるなら、「」を使わず地の文に間接話法で書け)")
            }
            RejectReason::AmbiguousSpeaker { label, candidates } => {
                format!("話者 '{label}' は {} のどれか判別できない (speaker には id を書け)", candidates.join(" / "))
            }
            RejectReason::UnknownSpeaker { label, candidates } => {
                format!("話者 '{label}' は登場人物 {} に似ているが一致しない (その人物なら speaker に id を書け。別の名もない人物なら、登場人物の名前を含まない呼び名にせよ)", candidates.join(" / "))
            }
            RejectReason::EmptyNarration => {
                "語り (narration) に本文が無い (プレイヤーの画面に出るのは narration だけで、summary は出ない。何が見え、誰がどう応じ、何が起きたかを、text に本文を書いた段で 1 つ以上書け)".to_string()
            }
            RejectReason::VoteNotDeclared => {
                "この盤面に投票の仕組みは無い (cast_vote は使えない。意図は別の行動・語りで表せ)"
                    .to_string()
            }
            RejectReason::VoteResolveNotAllowed => {
                "開票はあなたが起こせない (開票は筋書きの出来事でのみ行われる)".to_string()
            }
            RejectReason::UnknownChallenge { challenge } => {
                format!("'{challenge}' という挑戦はこのシナリオに存在しない")
            }
            RejectReason::ChallengeLocked { challenge, requirement, unmet, broken_by } => {
                format!("'{challenge}' にはまだ挑めない (必要: {}){}", requirement_ja(requirement, unmet), broken_ja(broken_by))
            }
            RejectReason::ChallengeExhausted { challenge, entity, max } => {
                format!(
                    "{entity} はこのターンにもう '{challenge}' へ挑めない (1 ターンに {max} 回まで。次のターンなら挑める)"
                )
            }
            RejectReason::UnknownContest { contest } => {
                format!("このシナリオに対決 '{contest}' は存在しない")
            }
            RejectReason::ContestLocked { contest, requirement, unmet, broken_by } => {
                format!("対決 '{contest}' はまだ開けない (必要: {}){}", requirement_ja(requirement, unmet), broken_ja(broken_by))
            }
            RejectReason::ContestInProgress => {
                "対決が進行中 — 決着がつくまで他の行動はできない".to_string()
            }
        }
    }

    fn en(&self) -> String {
        match self {
            RejectReason::CurrentLocationMissing { location } => {
                format!("current location '{location}' does not exist in the scenario")
            }
            RejectReason::ItemNotHere { item } => format!("'{item}' is not present in this location"),
            RejectReason::ItemGateUnmet { item, requirement, unmet, broken_by } => {
                format!("'{item}' cannot be taken yet (requires: {}){}", requirement_en(requirement, unmet), broken_en(broken_by))
            }
            RejectReason::ItemFixed { item } => {
                format!("'{item}' is a fixture and cannot be carried (use it where it is, without taking it)")
            }
            RejectReason::ItemAlreadyTaken { item } => {
                format!("'{item}' has already been taken from here and is gone")
            }
            RejectReason::ItemNotHeld { item, entity, held_by } => {
                if held_by.is_empty() {
                    format!("{entity} does not hold '{item}', so it cannot be dropped")
                } else {
                    format!(
                        "{entity} does not hold '{item}' (held by {}). To use or drop it, first give_item (from: {}, to: {entity}) and then remove_item in the same ops",
                        held_by.join(", "),
                        held_by[0]
                    )
                }
            }
            RejectReason::FlagNotAllowed { key, available } => {
                if available.is_empty() {
                    format!("flag '{key}' does not exist (no flags can be set in this scenario)")
                } else {
                    format!("flag '{key}' does not exist (available flags: {})", available.join(", "))
                }
            }
            RejectReason::FlagAuthoredOnly { key, available } => {
                let usable = if available.is_empty() {
                    "no flags can be set by you in this scenario".to_string()
                } else {
                    format!("flags you can set: {}", available.join(", "))
                };
                format!("flag '{key}' is reserved for authored events (triggers and challenge outcomes), so you cannot set_flag it, true or false (the engine records it when that event happens; drop this set_flag. {usable})")
            }
            RejectReason::FlagGateUnmet { key, requirement, unmet, broken_by } => {
                format!("flag '{key}' cannot be set yet (requires: {}){}", requirement_en(requirement, unmet), broken_en(broken_by))
            }
            RejectReason::NoExit { to } => format!("there is no exit to '{to}'"),
            RejectReason::MoveGateUnmet { to, requirement, unmet, broken_by } => {
                format!("cannot move to '{to}' yet (requires: {}. once met, move will succeed — do not narrate the move as done){}", requirement_en(requirement, unmet), broken_en(broken_by))
            }
            RejectReason::DiceSidesInvalid => "a die must have at least 1 side".to_string(),
            RejectReason::UnknownStat { entity, key } => {
                format!("{entity} has no stat '{key}' (for an NPC's stat, set entity to that NPC)")
            }
            RejectReason::DivideByZero { key } => format!("cannot divide stat '{key}' by zero"),
            RejectReason::TabooViolated { entity } => {
                format!("that action violates {entity}'s taboo")
            }
            RejectReason::SkillGrantNotAllowed { entity, skill } => {
                format!("{entity} cannot awaken the skill '{skill}' on a whim (skills awaken only through authored events)")
            }
            RejectReason::AttributeSetNotAllowed { entity, key } => {
                format!("{entity} cannot rewrite '{key}' on a whim (attributes change only through authored events)")
            }
            RejectReason::TurnRecordNotAllowed { entity, key } => {
                format!("{entity} cannot stamp the turn into '{key}' (time is recorded only through authored events)")
            }
            RejectReason::PresenceSetNotAllowed { entity } => {
                format!("{entity} cannot enter or leave the scene on a whim (presence changes only through authored events)")
            }
            RejectReason::StatRollNotAllowed { entity, key } => {
                format!("you cannot roll dice to change {entity}'s '{key}' (variable amounts are rolled only by authored events; use check/check_under or a challenge instead)")
            }
            RejectReason::UnknownEntity { entity } => {
                format!("cannot give to '{entity}' because it does not exist in this scenario")
            }
            RejectReason::ChallengeLocked { challenge, requirement, unmet, broken_by } => {
                format!("'{challenge}' cannot be attempted yet (requires: {}){}", requirement_en(requirement, unmet), broken_en(broken_by))
            }
            RejectReason::ChallengeExhausted { challenge, entity, max } => {
                format!("{entity} cannot attempt '{challenge}' again this turn (limit {max} per turn; it is available again next turn)")
            }
            RejectReason::UnknownContest { contest } => {
                format!("there is no contest '{contest}' in this scenario")
            }
            RejectReason::ContestLocked { contest, requirement, unmet, broken_by } => {
                format!("contest '{contest}' cannot be opened yet (requires: {}){}", requirement_en(requirement, unmet), broken_en(broken_by))
            }
            RejectReason::ContestInProgress => {
                "a contest is in progress — nothing else can happen until it is settled".to_string()
            }
            RejectReason::UnknownChallenge { challenge } => {
                format!("there is no challenge '{challenge}' in this scenario")
            }
            RejectReason::EntityNotAlive { entity } => {
                format!("{entity} is no longer alive (the dead can neither vote nor be voted for)")
            }
            RejectReason::VoteNotAllowed { voter } => {
                format!("{voter} cannot vote in the current situation (check the phase and voting rights)")
            }
            RejectReason::SpeakerControlled { speaker } => {
                format!("you cannot write lines for {speaker} (the protagonist and companions controlled by players speak for themselves; drop that segment and describe reactions in prose)")
            }
            RejectReason::SpeakerNotPresent { speaker, present } => {
                let here = if present.is_empty() { "nobody".to_string() } else { present.join(", ") };
                format!("{speaker} is not here and cannot speak (present now: {here}; write lines with one of these ids. To convey words from someone who is not here, such as over the phone, report them in prose as indirect speech, without quotation marks)")
            }
            RejectReason::AmbiguousSpeaker { label, candidates } => {
                format!("speaker '{label}' could be any of {} (use the id as the speaker)", candidates.join(" / "))
            }
            RejectReason::UnknownSpeaker { label, candidates } => {
                format!("speaker '{label}' resembles {} but does not match (if it is that character, use the id; for an unnamed extra, use a label that does not contain a character's name)", candidates.join(" / "))
            }
            RejectReason::EmptyNarration => {
                "the narration has no text (the player sees only the narration, never the summary; write at least one segment whose text says what the player sees, who responds and how, and what happens)".to_string()
            }
            RejectReason::VoteNotDeclared => {
                "this scenario has no voting mechanism (cast_vote is unavailable; express the intent through other actions)".to_string()
            }
            RejectReason::VoteResolveNotAllowed => {
                "you cannot resolve the vote (tallying only happens as an authored event)".to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 同じ構造化理由が言語ごとに正しくレンダリングされる (多言語の最小証明)。
    #[test]
    fn localizes_to_each_language() {
        let r = RejectReason::ItemNotHere { item: "master_key".into() };
        assert!(r.localize(Lang::Ja).contains("存在しない"));
        assert!(r.localize(Lang::En).contains("not present"));
        assert!(r.localize(Lang::Ja).contains("master_key"), "id は言語に依らず保持");

        let z = RejectReason::DivideByZero { key: "gold".into() };
        assert!(z.localize(Lang::Ja).contains("ゼロ"));
        assert!(z.localize(Lang::En).contains("zero"));
    }

    /// spec 35「改訂: その場にいない相手の言葉」: 不在の話者の却下は、今いる人物で書き直す道だけでなく、
    /// その場にいない相手 (電話越しなど) の言葉を「」なしの間接話法で地の文に書く道も示す。
    /// 「」なしを言わないと、地の文の「」= 照合を素通りする穴 (D3) へ誘ってしまう。
    #[test]
    fn speaker_not_present_points_to_indirect_speech_without_quotes() {
        let r = RejectReason::SpeakerNotPresent { speaker: "ui".into(), present: vec![] };
        let ja = r.localize(Lang::Ja);
        assert!(ja.contains("ui") && ja.contains("誰もいない"), "従来の中身は残す: {ja}");
        assert!(ja.contains("電話越し"), "{ja}");
        assert!(ja.contains("間接話法"), "{ja}");
        assert!(ja.contains("「」を使わず"), "{ja}");

        let en = r.localize(Lang::En);
        assert!(en.contains("ui") && en.contains("nobody"), "{en}");
        assert!(en.contains("phone"), "{en}");
        assert!(en.contains("indirect speech"), "{en}");
        assert!(en.contains("without quotation marks"), "{en}");
    }

    /// 空の語りの却下は「何を書けば通るか」を言う。要約だけ書いて語りを空にした実例 (spec 43 Phase E) が
    /// 相手なので、summary は画面に出ないことも日英の両方で言う。
    #[test]
    fn empty_narration_says_what_to_write() {
        let ja = RejectReason::EmptyNarration.localize(Lang::Ja);
        assert!(ja.contains("narration") && ja.contains("summary は出ない") && ja.contains("段で 1 つ以上書け"), "{ja}");
        let en = RejectReason::EmptyNarration.localize(Lang::En);
        assert!(en.contains("narration") && en.contains("never the summary") && en.contains("at least one segment"), "{en}");
    }

    /// 筋書き専権のフラグへの set_flag は「存在しない」と言わない (宣言はある)。誰が立てるか・
    /// この op を外せ・使える語彙を言う。未宣言 (FlagNotAllowed) の文は従来どおり「存在しない」。
    #[test]
    fn authored_only_flag_is_not_called_nonexistent() {
        let with = RejectReason::FlagAuthoredOnly { key: "met_reiko".into(), available: vec!["talked".into()] };
        let ja = with.localize(Lang::Ja);
        assert!(!ja.contains("存在しない"), "宣言のあるフラグを無いと言わない: {ja}");
        assert!(ja.contains("met_reiko") && ja.contains("筋書きの出来事"), "{ja}");
        assert!(ja.contains("set_flag できない") && ja.contains("外せ"), "{ja}");
        assert!(ja.contains("talked"), "使える語彙を載せる: {ja}");
        let en = with.localize(Lang::En);
        assert!(!en.contains("does not exist"), "{en}");
        assert!(en.contains("authored events") && en.contains("drop this set_flag") && en.contains("talked"), "{en}");

        let none = RejectReason::FlagAuthoredOnly { key: "met_reiko".into(), available: vec![] };
        assert!(none.localize(Lang::Ja).contains("set_flag できるフラグは無い"), "{}", none.localize(Lang::Ja));
        assert!(!none.localize(Lang::Ja).contains("存在しない"));

        let unknown = RejectReason::FlagNotAllowed { key: "ghost".into(), available: vec![] };
        assert!(unknown.localize(Lang::Ja).contains("存在しない"), "未宣言は従来どおり");
    }
}
