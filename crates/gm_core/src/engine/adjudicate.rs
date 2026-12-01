//! 裁定 — `adjudicate` と op の検証 (state を変えない純粋関数。逐次射影 spec 09・禁忌)。

use super::*;
use super::apply::{apply_deterministic_op, apply_ops};
use super::decision::decision_enabled;

/// `ItemNotHeld` を「誰が持っているか」つきで組む (射影中の state を見るので、同じ ops の
/// 先行 op で渡した/受け取った結果も反映される)。#95 の隣: NPC が持つ物を主人公が
/// `remove_item` で使おうとしたとき、文面が give_item で戻す手順を名指せる。
fn item_not_held(state: &GameState, entity: &str, item: &str) -> RejectReason {
    let held_by: Vec<String> = state
        .inventory
        .iter()
        .filter(|(e, items)| e.as_str() != entity && items.contains(item))
        .map(|(e, _)| e.clone())
        .collect();
    RejectReason::ItemNotHeld { item: item.to_string(), entity: entity.to_string(), held_by }
}

/// 唯一の裁定者。**`state` を一切変更しない純粋関数**。
///
/// 1つでも不正な op があれば `Reject` を返す (理由は全件収集)。
pub fn adjudicate(state: &GameState, scenario: &Scenario, delta: &StateDelta) -> Verdict {
    if scenario.location(&state.location).is_none() {
        return Verdict::Reject {
            reasons: vec![RejectReason::CurrentLocationMissing {
                location: state.location.clone(),
            }],
        };
    }

    let mut reasons = Vec::new();

    // op の力学 (所持/移動/gate/stat 宣言) を**書かれた順**に検証 (逐次射影、spec 09)。
    validate_ops(&mut reasons, state, scenario, delta);

    // 硬い禁忌 (Phase B): op 単体が合法なら、delta 適用後に taboo(Gate) が真化しないか検査。
    // adjudicate は純粋なので state の clone へ射影 (project) して評価する。
    if reasons.is_empty() {
        check_taboos(&mut reasons, state, scenario, delta);
    }

    if reasons.is_empty() {
        Verdict::Accept
    } else {
        Verdict::Reject { reasons }
    }
}

/// op 単体の力学を検証して reasons に積む (taboo は別。state を変えない)。
///
/// **逐次射影裁定 (spec 09-A)**: op を書かれた順に検証し、受理できた op の**決定論的効果**を
/// 射影クローンへ仮適用してから次の op を検証する — 裁定は apply のドライラン。
/// 「拾ってから使う」のような段取りが 1 delta で通る (裁定と適用の時点ズレの catch-22 を根絶、
/// mujinto 実測 2026-07-09)。ダイス op (roll/check/attempt) は検証のみで帰結を射影しない
/// (出目は apply 時確定・純粋な裁定は RNG を消費できない) — 判定結果に依存する後続手は
/// 従来どおり次ターン。適用は [`apply_deterministic_op`] を実 apply と共有し、
/// 射影と実適用の乖離を構造的に防ぐ。
fn validate_ops(
    reasons: &mut Vec<RejectReason>,
    state: &GameState,
    scenario: &Scenario,
    delta: &StateDelta,
) {
    let mut proj = state.clone();
    // 射影に載せた op 列: (仮適用した op, それを書いた LLM の op = 責めを負う側)。
    // attempt_challenge の共通効果は authored なので、責めは attempt_challenge 自身に付く。
    let mut applied: Vec<(StateOp, StateOp)> = Vec::new();
    // 同一デルタ内の挑戦回数 (challenge, 主体) → 回数。`ChallengeDef.max_per_turn` の検査用。
    // **cross-op の制約なので validate_op (1 op 単位) ではなくこのループが持つ。**
    let mut attempts: BTreeMap<(String, String), u32> = BTreeMap::new();
    for op in &delta.ops {
        let before = reasons.len();
        validate_op(reasons, &proj, scenario, op);
        // 自壊する束の名指し (2026-09-03): gate 未達がターン開始時には真だったなら、それを
        // 壊した先行 op を理由に載せる。射影裁定は「画面では満たしているのに『必要』と言われる」
        // 怪奇 (#50 の item 版) を作りうるので、理由は壊した犯人を語らねばならない (#42)。
        for r in reasons[before..].iter_mut() {
            annotate_broken_premise(r, state, scenario, &applied);
        }
        // 回数上限 (2026-09-01)。LLM が同じ challenge を並べて authored 効果を積み増すのを塞ぐ
        // — `requires` はダイス op の帰結が非射影 (spec 09) ゆえターンの内側では効かない。
        // 数えるのは (challenge, 主体) の組 = 仲間 2 人が 1 回ずつ挑むのは正当なまま。
        if let StateOp::AttemptChallenge { entity, challenge } = op {
            if let Some(def) = scenario.challenge(challenge) {
                let subject = def.entity.clone().unwrap_or_else(|| entity.clone());
                let n = attempts.entry((challenge.clone(), subject.clone())).or_insert(0);
                *n += 1;
                if let Some(max) = def.max_per_turn {
                    if *n > max {
                        reasons.push(RejectReason::ChallengeExhausted {
                            challenge: challenge.clone(),
                            entity: subject,
                            max,
                        });
                    }
                }
            }
        }
        // この op が合法なら射影へ仮適用 (不正な op は射影に乗せず、残りは現射影で診断を続ける)。
        if reasons.len() == before {
            apply_deterministic_op(&mut proj, scenario, op);
            applied.push((op.clone(), op.clone()));
            // ダイス op の帰結は原則非射影 (出目は apply 時確定) だが、attempt_challenge の
            // **全帰結に共通する効果**だけは射影する — どの出目でも必ず起きる = 裁定時に
            // 確定扱いしても「裁定は適用のドライラン」の健全性を破らない。日次フラグを
            // 全帰結に書く作法 ([挑戦, 帰宅 move] の束ね) が一発受理になる。
            // 帰結**依存**の効果 (片側だけ/tier) は従来どおり非射影 = ダイスはターンを割る。
            if let StateOp::AttemptChallenge { challenge, .. } = op {
                if let Some(def) = scenario.challenge(challenge) {
                    for eff in guaranteed_challenge_effects(scenario, def) {
                        apply_deterministic_op(&mut proj, scenario, &eff);
                        applied.push((eff, op.clone()));
                    }
                }
            }
        }
    }
}

/// 自壊する束の名指し: gate 未達系の理由について、その gate が**ターン開始時の state では真**
/// だったなら、射影に載せた op 列を開始時から順に再生し、最初に偽へ落とした op (責めを負う側)
/// を `broken_by` に載せる。開始時から偽なら本当に未達なので触らない。delta は小さいので
/// O(n²) の clone は無視できる。
fn annotate_broken_premise(
    reason: &mut RejectReason,
    start: &GameState,
    scenario: &Scenario,
    applied: &[(StateOp, StateOp)],
) {
    let (requirement, broken_by) = match reason {
        RejectReason::ItemGateUnmet { requirement, broken_by, .. }
        | RejectReason::FlagGateUnmet { requirement, broken_by, .. }
        | RejectReason::MoveGateUnmet { requirement, broken_by, .. }
        | RejectReason::ChallengeLocked { requirement, broken_by, .. }
        | RejectReason::ContestLocked { requirement, broken_by, .. } => (&*requirement, broken_by),
        _ => return,
    };
    if applied.is_empty() || !requirement.eval(start, scenario) {
        return;
    }
    let mut replay = start.clone();
    for (eff, blame) in applied {
        apply_deterministic_op(&mut replay, scenario, eff);
        if !requirement.eval(&replay, scenario) {
            *broken_by = Some(blame.clone());
            return;
        }
    }
}

/// challenge の**全帰結に共通する効果** = 出目に依らず必ず起きる op 列。
/// on_success と on_failure の効果の**多重集合の交差** (過剰射影は誤受理の芽なので個数も厳密) と、
/// 両帰結が同じフラグを立てる場合の set_flag。tier は加算的で outcome 効果を打ち消さないため
/// 交差の健全性に影響しない (tier 限定の効果は共通でないので入らない)。片側が None なら空。
fn guaranteed_challenge_effects(scenario: &Scenario, def: &crate::spine::ChallengeDef) -> Vec<StateOp> {
    // spec 18 Phase B: 決断つき challenge は最終スロットが on_push_failure/買い上げ先まで
    // 広がる (どの帰結で確定するかは決断次第) ため「全帰結共通」を静的に保証できない →
    // 射影しない (過剰射影は誤受理の芽 — 安全側)。pushable の既定を false (opt-in) にした
    // 理由の一つがこれ: 既存 content の束ね受理 (spec 09) を黙って壊さない。
    if decision_enabled(scenario, def) {
        return Vec::new();
    }
    // 2 帰結の多重集合の厳密交差 (順序保存は左側基準)。
    fn intersect_effects(a: &[StateOp], b: &[StateOp]) -> Vec<StateOp> {
        let mut pool: Vec<&StateOp> = b.iter().collect();
        let mut out: Vec<StateOp> = Vec::new();
        for e in a {
            if let Some(i) = pool.iter().position(|p| *p == e) {
                pool.remove(i);
                out.push(e.clone());
            }
        }
        out
    }
    // spec 21 確定行動: 判定が無い = どの経路でも on_success しか起きない → **全部が確定効果**。
    // これで「装備する + 移動する」のような束ねが 1 ターンで通る (ダイス challenge は帰結が
    // apply 時確定ゆえ必ずターンを割る、との対比)。
    if def.resolution == crate::spine::Resolution::None {
        let mut out = Vec::new();
        if let Some(o) = &def.on_success {
            if let Some(flag) = &o.flag {
                out.push(StateOp::SetFlag { key: flag.clone(), value: true });
            }
            out.extend(o.effects.iter().cloned());
        }
        return out;
    }
    if def.resolution == crate::spine::Resolution::Percentile {
        // percentile: 6 degree すべての解決先スロットで交差する (どの出目でも必ず起きるもの
        // だけが確定扱いできる)。どれか 1 つでもスロット無し (=その degree は効果ゼロ) なら空。
        const DEGREES: [&str; 6] = ["critical", "extreme", "hard", "regular", "failure", "fumble"];
        let mut slots = Vec::with_capacity(6);
        for d in DEGREES {
            match resolve_degree_slot(def, d) {
                Some(o) => slots.push(o),
                None => return Vec::new(),
            }
        }
        let mut out: Vec<StateOp> = slots[0].effects.clone();
        for o in &slots[1..] {
            out = intersect_effects(&out, &o.effects);
        }
        // 全スロットが同じフラグを立てる場合のみ確定 set_flag。
        if let Some(f0) = slots[0].flag.as_ref() {
            if slots.iter().all(|o| o.flag.as_ref() == Some(f0)) {
                out.push(StateOp::SetFlag { key: f0.clone(), value: true });
            }
        }
        return out;
    }
    let (Some(s), Some(f)) = (&def.on_success, &def.on_failure) else {
        return Vec::new();
    };
    let mut out = intersect_effects(&s.effects, &f.effects);
    if let (Some(sf), Some(ff)) = (&s.flag, &f.flag) {
        if sf == ff {
            out.push(StateOp::SetFlag { key: sf.clone(), value: true });
        }
    }
    out
}

/// 1 op の力学を `state` (裁定では射影クローン) に対して検証する。
fn validate_op(
    reasons: &mut Vec<RejectReason>,
    state: &GameState,
    scenario: &Scenario,
    op: &StateOp,
) {
    // 現在地は射影を追う (Move を含む delta では以降の op を移動先で検証する)。
    let loc = match scenario.location(&state.location) {
        Some(l) => l,
        None => {
            reasons.push(RejectReason::CurrentLocationMissing {
                location: state.location.clone(),
            });
            return;
        }
    };
    {
        match op {
            StateOp::AddItem { item } => {
                // 既に所持しているなら**受理して no-op** (spec 09-B: 「念のための再拾得」を
                // 害なく受ける。inventory は集合なので複製は構造的に起きず、複製穴の守りは
                // taken_items = take:once の再取得却下が担い続ける)。
                if state.has_item(PLAYER, item) {
                    return;
                }
                match loc.items.get(item) {
                    None => reasons.push(RejectReason::ItemNotHere { item: item.clone() }),
                    Some(li) => match li.take() {
                        // 備え付けは取れない。理由が「その場で使える」を LLM に説明する。
                        TakeMode::Fixed => {
                            reasons.push(RejectReason::ItemFixed { item: item.clone() });
                        }
                        // once は持ち去り済みなら再取得 (複製) を遮断。
                        TakeMode::Once if state.already_taken(&state.location, item) => {
                            reasons.push(RejectReason::ItemAlreadyTaken { item: item.clone() });
                        }
                        _ => {
                            if !li.when().eval(state, scenario) {
                                reasons.push(RejectReason::ItemGateUnmet {
                                    item: item.clone(),
                                    requirement: li.when().clone(),
                                    unmet: li.when().unmet(state, scenario),
                                    broken_by: None,
                                });
                            }
                        }
                    },
                }
            }
            StateOp::RemoveItem { item } => {
                if !state.has_item(PLAYER, item) {
                    reasons.push(item_not_held(state, PLAYER, item));
                }
            }
            StateOp::GiveItem { from, to, item } => {
                // 持っていない物は渡せない (#23 の engine 側バックストップ)。
                if !state.has_item(from, item) {
                    reasons.push(item_not_held(state, from, item));
                }
                // 幻のキャラには渡せない (閉世界)。
                if !scenario.knows_entity(to) {
                    reasons.push(RejectReason::UnknownEntity { entity: to.clone() });
                }
            }
            StateOp::SetFlag { key, value } => {
                if !scenario.allowed_flags.contains(key) {
                    // 使えるフラグの語彙 (allowed − authored 専権) を却下理由に載せ、
                    // self-repair が一発で正しい名前へ修正できるようにする (#31 の entity と同型)。
                    reasons.push(RejectReason::FlagNotAllowed {
                        key: key.clone(),
                        available: scenario.usable_flags().into_iter().collect(),
                    });
                    return;
                }
                // authored 専権フラグ (トリガー/challenge の帰結が書く) は LLM が true にも
                // **false にも**倒せない (筋書きの先取り/巻き戻しの遮断)。従来この検査が無く、
                // 語彙の除外は prompt 層のみ = `value:false` は素通りで受理されていた (#50:
                // GM が「退勤」の意味論で会社フラグを false に倒し、同 delta の move gate を
                // 自分で壊す / 単独なら authored 機構を静かに妨害できた)。トリガー効果は
                // `apply_ops` 直行なので従来どおり書ける (grant_skill 等の op 専権と同型)。
                // 宣言はあるので FlagNotAllowed (「存在しない」) とは分ける (E-2 2026-12-02)。
                if scenario.authored_only_flags().contains(key) {
                    reasons.push(RejectReason::FlagAuthoredOnly {
                        key: key.clone(),
                        available: scenario.usable_flags().into_iter().collect(),
                    });
                    return;
                }
                if *value {
                    let gate = scenario.flag_gate(key);
                    if !gate.eval(state, scenario) {
                        let unmet = gate.unmet(state, scenario);
                        reasons.push(RejectReason::FlagGateUnmet {
                            key: key.clone(),
                            requirement: gate,
                            unmet,
                            broken_by: None,
                        });
                    }
                }
            }
            StateOp::Move { to } => match loc.exits.iter().find(|e| &e.to == to) {
                None => reasons.push(RejectReason::NoExit { to: to.clone() }),
                Some(exit) => {
                    if !exit.gate.eval(state, scenario) {
                        // 必要条件を理由に載せる (#42): 「未達」だけでは LLM が move を諦める。
                        reasons.push(RejectReason::MoveGateUnmet {
                            to: to.clone(),
                            requirement: exit.gate.clone(),
                            unmet: exit.gate.unmet(state, scenario),
                            broken_by: None,
                        });
                    }
                }
            },
            StateOp::RequestRoll { sides, dc: _ } => {
                if *sides < 1 {
                    reasons.push(RejectReason::DiceSidesInvalid);
                }
                // 出目はエンジンが振る。LLM は結果を主張できない (op 構造上不可能)。
            }
            StateOp::Check { entity, stat, sides, dc: _ } => {
                if *sides < 1 {
                    reasons.push(RejectReason::DiceSidesInvalid);
                }
                // 修正に使う stat は宣言済みでなければならない (幻ステータスで判定を盛れない)。
                if !scenario.knows_stat(entity, stat) {
                    reasons.push(RejectReason::UnknownStat { entity: entity.clone(), key: stat.clone() });
                }
            }
            StateOp::CheckUnder { entity, key } => {
                // d100 ロールアンダー (spec 16)。面数は様式で固定 (100) なので検証は stat 宣言のみ
                // (幻技能で判定できない。目標値=stat 現在値はエンジンが apply 時に読む)。
                if !scenario.knows_stat(entity, key) {
                    reasons.push(RejectReason::UnknownStat { entity: entity.clone(), key: key.clone() });
                }
            }
            StateOp::RollStat { entity, key, .. } => {
                // 可変量ダイスは authored 専権 (spec 16) — LLM がダメージ/SAN 減少の量を
                // 自分で振る経路を作らない。trigger/challenge effects は apply_ops 直行。
                reasons.push(RejectReason::StatRollNotAllowed {
                    entity: entity.clone(),
                    key: key.clone(),
                });
            }
            StateOp::AttemptChallenge { entity, challenge } => {
                // 閉世界: 宣言された challenge にしか挑めない (幻チャレンジ遮断)。
                match scenario.challenge(challenge) {
                    None => reasons.push(RejectReason::UnknownChallenge {
                        challenge: challenge.clone(),
                    }),
                    Some(def) => {
                        // 前提条件 (requires Gate) が未達なら、まだ挑めない (挑戦の解禁/封鎖)。
                        if let Some(req) = &def.requires {
                            if !req.eval(state, scenario) {
                                reasons.push(RejectReason::ChallengeLocked {
                                    challenge: challenge.clone(),
                                    requirement: req.clone(),
                                    unmet: req.unmet(state, scenario),
                                    broken_by: None,
                                });
                            }
                        }
                        // 判定の素性は authored。主体も authored 固定 (def.entity) があれば
                        // それが op の entity を上書きする (LLM の entity 省略/誤指定に依らない)。
                        // stat 修正を使う場合のみ、判定主体がその stat を宣言済みであること。
                        let subject = def.entity.as_ref().unwrap_or(entity);
                        if let Some(stat) = &def.stat {
                            if !scenario.knows_stat(subject, stat) {
                                reasons.push(RejectReason::UnknownStat {
                                    entity: subject.clone(),
                                    key: stat.clone(),
                                });
                            }
                        }
                        // 式修正 (spec 19) の参照 stat も実際の主体で検査する (load 時 validate は
                        // 既定主体で見るが、op の entity 上書きで主体が変わりうる — 二層目)。
                        if let Some(xsrc) = &def.expr {
                            if let Ok(x) = crate::expr::parse_expr(xsrc) {
                                for key in x.stats() {
                                    if !scenario.knows_stat(subject, &key) {
                                        reasons.push(RejectReason::UnknownStat {
                                            entity: subject.clone(),
                                            key,
                                        });
                                    }
                                }
                            }
                        }
                        // 面数は additive のみの概念 (percentile は d100 固定・sides=0 が正、
                        // 確定行動 (spec 21) はそもそも振らない。形の整合は load 時 validate が
                        // 保証済み — spec 16/21)。
                        if def.resolution == crate::spine::Resolution::Additive && def.sides < 1 {
                            reasons.push(RejectReason::DiceSidesInvalid);
                        }
                    }
                }
            }
            StateOp::AttemptContest { contest } => {
                // 対決の開始 (spec 18 Phase C)。素性は authored — LLM は id を選ぶだけ。
                if state.pending_contest.is_some() {
                    reasons.push(RejectReason::ContestInProgress);
                }
                match scenario.contest(contest) {
                    None => {
                        reasons.push(RejectReason::UnknownContest { contest: contest.clone() })
                    }
                    Some(def) => {
                        if let Some(req) = &def.requires {
                            if !req.eval(state, scenario) {
                                reasons.push(RejectReason::ContestLocked {
                                    contest: contest.clone(),
                                    requirement: req.clone(),
                                    unmet: req.unmet(state, scenario),
                                    broken_by: None,
                                });
                            }
                        }
                    }
                }
            }
            StateOp::AdjustStat { entity, key, delta: _ } => {
                if !scenario.knows_stat(entity, key) {
                    reasons.push(RejectReason::UnknownStat { entity: entity.clone(), key: key.clone() });
                }
                // 算術 (current + delta) と境界クランプは apply がエンジンとして行う。
            }
            StateOp::ScaleStat { entity, key, num: _, den } => {
                if !scenario.knows_stat(entity, key) {
                    reasons.push(RejectReason::UnknownStat { entity: entity.clone(), key: key.clone() });
                }
                if *den == 0 {
                    reasons.push(RejectReason::DivideByZero { key: key.clone() });
                }
            }
            StateOp::GrantSkill { entity, skill } => {
                // 能力の開花は authored トリガーの専権。LLM 提案は常に却下 (メアリー・スー遮断)。
                // trigger effects は apply_ops 直行なのでこの検証を通らず付与できる。
                reasons.push(RejectReason::SkillGrantNotAllowed {
                    entity: entity.clone(),
                    skill: skill.clone(),
                });
            }
            StateOp::SetAttribute { entity, key, .. } => {
                // 属性の書き換えも authored トリガーの専権。LLM 提案は常に却下 (クラス捏造遮断)。
                // trigger effects は apply_ops 直行なのでこの検証を通らず書き換えられる。
                reasons.push(RejectReason::AttributeSetNotAllowed {
                    entity: entity.clone(),
                    key: key.clone(),
                });
            }
            StateOp::RecordTurn { entity, key } => {
                // ターンの刻みも authored トリガーの専権。LLM 提案は常に却下 (タイマー詐称遮断)。
                // trigger effects は apply_ops 直行なのでこの検証を通らず刻める。
                reasons.push(RejectReason::TurnRecordNotAllowed {
                    entity: entity.clone(),
                    key: key.clone(),
                });
            }
            StateOp::SetPresence { entity, .. } | StateOp::MoveCharacter { entity, .. } => {
                // 登場/退場も authored トリガーの専権。LLM 提案は常に却下 (キャラ勝手登場の捏造遮断)。
                // trigger effects は apply_ops 直行なのでこの検証を通らず登場/退場させられる。
                // キャラを別の場所へ行かせる (move_character) も presence の変更なので同じ理由で却下。
                reasons.push(RejectReason::PresenceSetNotAllowed {
                    entity: entity.clone(),
                });
            }
            StateOp::CastVote { voter, target } => {
                // 票の意図は LLM が出せる。ただし受理は「盤面に投票機構がある + 両者生存 +
                // vote_rules のいずれかに合致 (デフォルト拒否)」をエンジンが裁く (spec 06 Phase C)。
                // vote_rules が空 = 投票の無いゲーム。機構の不在を名指しで却下する
                // (死者/局面の理由を出すと self-repair が誤った方向に直そうとする、#35)。
                if scenario.vote_rules.is_empty() {
                    reasons.push(RejectReason::VoteNotDeclared);
                    return;
                }
                if !scenario.knows_entity(voter) {
                    reasons.push(RejectReason::UnknownEntity { entity: voter.clone() });
                    return;
                }
                if !scenario.knows_entity(target) {
                    reasons.push(RejectReason::UnknownEntity { entity: target.clone() });
                    return;
                }
                // 生死は **生存 stat を持つ entity にだけ** 意味を持つ (role_assignment が seed
                // する)。未宣言 = 生死の概念が無い盤面/キャラで、0 と誤読して死者扱いしない
                // (従来は生存 seed の無い盤面で全員が死者になり投票が構造的に不可能だった、#35)。
                let alive = |e: &str| {
                    state
                        .entities
                        .get(e)
                        .and_then(|stats| stats.get("生存"))
                        // MSRV 1.80 のため is_none_or (1.82〜) は使わない。
                        .map_or(true, |v| *v == 1)
                };
                if !alive(voter) {
                    reasons.push(RejectReason::EntityNotAlive { entity: voter.clone() });
                    return;
                }
                if !alive(target) {
                    reasons.push(RejectReason::EntityNotAlive { entity: target.clone() });
                    return;
                }
                let allowed = scenario.vote_rules.iter().any(|rule| {
                    let voter_ok = match &rule.voter_attribute {
                        None => true, // voter 条件なし = 生存者なら誰でも
                        Some(va) => state.attribute_of(voter, &va.key) == va.value,
                    };
                    rule.when.eval(state, scenario) && voter_ok
                });
                if !allowed {
                    reasons.push(RejectReason::VoteNotAllowed { voter: voter.clone() });
                }
            }
            StateOp::ResolveVote => {
                // 開票は authored トリガーの専権 (効果 op 第5例)。LLM 提案は常に却下
                // (開票結果の捏造遮断)。trigger effects は apply_ops 直行なので開票できる。
                reasons.push(RejectReason::VoteResolveNotAllowed);
            }
        }
    }
}

/// delta を `state` の clone に射影し、各キャラの taboo(Gate) が **false→true** に
/// 真化するなら却下理由を積む (硬い禁忌の強制)。射影は純粋 (元 state は不変)。
fn check_taboos(
    reasons: &mut Vec<RejectReason>,
    state: &GameState,
    scenario: &Scenario,
    delta: &StateDelta,
) {
    // taboo を持つキャラが居なければ射影コストを払わない。
    if scenario.characters.values().all(|c| c.taboos.is_empty()) {
        return;
    }
    let mut projected = state.clone();
    // clone への射影 (dice/jud定 は捨て、taboo 評価のためだけに state を進める)。
    apply_ops(&mut projected, scenario, delta, &mut Vec::new(), &mut Vec::new(), &mut Vec::new(), &mut Vec::new());
    for (eid, def) in &scenario.characters {
        for taboo in &def.taboos {
            if !taboo.eval(state, scenario) && taboo.eval(&projected, scenario) {
                reasons.push(RejectReason::TabooViolated { entity: eid.clone() });
            }
        }
    }
}
