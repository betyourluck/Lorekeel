//! プレイヤーが振るダイス (spec 18) — 決断つき判定と対決のラウンド。

use gm_core::{is_goal, CheckOutcome, ImageHold, ImageMode};
use harness::resolve_recall;
use serde::Serialize;

use crate::commands::party::RevealView;
use crate::commands::saves::autosave;
use crate::map_view::{map_view, MapView};
use crate::session::SharedSession;
use crate::views::{
    contest_view, decision_view, goal_view, normalize, resolve_sustained_cg, state_view, BeatView,
    CheckView, ContestView, DecisionView, StatRollView, StateView,
};

/// 決断の確定結果 view (spec 18 Phase B)。frontend が最終の判定行・語り・発火ビートを
/// 会話ログへ差し込み、state パネルを更新する。
#[derive(Serialize)]
pub(crate) struct DecisionResultView {
    /// 最終の判定 (narration/sound/pushed/spent 込み)。プッシュは新しい出目 = 開帳カードで出す。
    pub(crate) check: CheckView,
    pub(crate) stat_rolls: Vec<StatRollView>,
    pub(crate) beats: Vec<BeatView>,
    /// 支払い (差分買い / プッシュ代償)。表示用。
    pub(crate) spent_from: Option<String>,
    pub(crate) spent_amount: Option<i64>,
    pub(crate) push_paid_from: Option<String>,
    pub(crate) push_paid_amount: Option<i64>,
    pub(crate) state: StateView,
    pub(crate) goal_reached: bool,
    pub(crate) goal_id: Option<String>,
    pub(crate) goal_title: Option<String>,
    pub(crate) goal_narration: Option<String>,
    /// 続けて次の決断が待っているか (1 ターン複数凍結時)。
    pub(crate) decision: Option<DecisionView>,
    pub(crate) map: MapView,
}

/// 決断 (受け入れ / プッシュ / 差分買い) を確定する (spec 18 Phase B)。
///
/// LLM を呼ばない「プレイヤー op」— engine が凍結していた帰結をここで原子適用する。
/// choice: "accept" | "push" | "buy" (+ degree)。確定後は autosave (正本が動いたので)。
/// 制限 (v1): 決断の帰結で campaign 遷移 goal に達しても自動遷移しない (次の通常ターンの
/// play_turn が advance する)。エピローグ生成もここでは行わない (goal バナーと結末文のみ)。
#[tauri::command]
pub(crate) async fn resolve_dice_decision(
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
pub(crate) struct ContestRoundView {
    /// player の振り (success = 勝ち)。伏せカードで開く。
    pub(crate) player: CheckView,
    /// 相手の振り (即開示)。narration にはラウンド帰結文を載せる (表示の合流点)。
    pub(crate) opponent: CheckView,
    /// player 視点: win / lose / tie。
    pub(crate) outcome: String,
    pub(crate) stat_rolls: Vec<StatRollView>,
    pub(crate) beats: Vec<BeatView>,
    /// 決着したら Some。digest は GM へ還流した 1 行と同じ文。
    pub(crate) ended: Option<ContestEndView>,
    pub(crate) state: StateView,
    pub(crate) goal_reached: bool,
    pub(crate) goal_id: Option<String>,
    pub(crate) goal_title: Option<String>,
    pub(crate) goal_narration: Option<String>,
    /// 続いていれば Some (次ラウンドの帳簿)。決着後は None。
    pub(crate) contest: Option<ContestView>,
    pub(crate) map: MapView,
}

#[derive(Serialize)]
pub(crate) struct ContestEndView {
    pub(crate) rounds: u32,
    pub(crate) wins: u32,
    pub(crate) losses: u32,
    pub(crate) ties: u32,
    pub(crate) reason: String,
    pub(crate) digest: String,
}

/// 対決を 1 ラウンド進める (spec 18 Phase C)。LLM は呼ばれない (トークンゼロ)。
/// 決着時は digest を継続文脈 + 経緯ログへ併記し (次の GM ターンが読む)、autosave する。
#[tauri::command]
pub(crate) async fn play_contest_round(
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
