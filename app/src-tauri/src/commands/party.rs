//! 多人数プレイ (spec 23 Phase B) — participants / 入力窓 / 開帳カウンタと宛先別の view。

use gm_core::{Scenario, PLAYER};
use serde::{Deserialize, Serialize};

use crate::map_view::map_view;
use crate::session::{GameSession, SharedSession};
use crate::views::{
    bgm_for, cast_view, contest_view, decision_view, effective_background, fact_views,
    facts_policy_str, log_line_view, normalize, present_characters, state_view, synopsis_view,
    GameView, ResumeView, StateView,
};

/// 卓の参加者 1 人 (契約 `Multiplayer.participants` の実装)。
/// 「誰がどの entity を操作するか」の正 — 合成 prompt の発話者名 = display_name /
/// ops の帰属 = entity_id / 宛先別 view の viewer 解決もこれ。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Participant {
    pub(crate) peer_id: String,
    pub(crate) entity_id: String,
    pub(crate) display_name: String,
}

/// 入力窓の現況 (participants 宣言順)。ホスト frontend が「入力待ち: ○○」表示と
/// 締切判断 (all_submitted) に使い、Phase D では timer_sync と併せてゲストにも配る。
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct InputStatusView {
    /// 提出済みの peer_id 列。
    pub(crate) submitted: Vec<String>,
    /// 未提出の peer_id 列 (締切で「黙っている」になる)。
    pub(crate) waiting: Vec<String>,
}

/// ダイス開帳の順序カウンタ (契約 `messages.reveal_order` の中身)。
/// total = このターンに伏せられたダイス行数 (rolls + checks + stat_rolls)、
/// revealed = 開帳済みの数。先着勝ち = ホストの受信順 (session lock の獲得順) で単調に進む。
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RevealView {
    pub(crate) revealed: u32,
    pub(crate) total: u32,
}

impl RevealView {
    /// 新しいダイス束で伏せ直す (受理ターン / プッシュ振り直し / 対決ラウンドの開始点)。
    pub(crate) fn conceal(total: usize) -> Self {
        Self { revealed: 0, total: total as u32 }
    }
    /// 次の 1 枚を開帳する (上限で飽和 = 二重クリック・競合は自然に無害)。
    pub(crate) fn advance(&mut self) {
        if self.revealed < self.total {
            self.revealed += 1;
        }
    }
    /// 全開帳 (演出オフ・脱出口)。
    pub(crate) fn complete(&mut self) {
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
pub(crate) fn validate_participants(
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
pub(crate) fn input_status_of(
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
    pub(crate) fn viewer_entity(&self) -> String {
        self.host_peer
            .as_deref()
            .and_then(|hp| self.participants.iter().find(|p| p.peer_id == hp))
            .map(|p| p.entity_id.clone())
            .unwrap_or_else(|| PLAYER.to_string())
    }

    /// harness prompt 層へ渡す party (2 人以上で多人数接地が入る)。
    pub(crate) fn party_members(&self) -> Vec<harness::PartyMember> {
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
// 多人数プレイの commands (spec 23 Phase B)。Phase C で RemoteTransport がこの同じ
// command 群を DataChannel 越しに叩く — B の時点では配送先が 1 人 (ホスト自身) なだけ。
// =============================================================================

/// 卓の参加者を宣言する (join フロー完了時にホスト frontend が呼ぶ)。
/// participants はセッション中不変 (契約) — 呼び直しは卓の張り直し (再接続) を意味し、
/// 入力窓はクリアされる。
#[tauri::command]
pub(crate) async fn set_participants(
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
pub(crate) async fn submit_turn_input(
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
pub(crate) async fn turn_input_status(
    session: tauri::State<'_, SharedSession>,
) -> Result<InputStatusView, String> {
    let guard = session.lock().await;
    let sess = guard.as_ref().ok_or("ゲームが開始されていません")?;
    Ok(input_status_of(&sess.participants, &sess.pending_inputs))
}

/// 指定参加者向けの宛先別 state view (Phase C/D でホスト frontend がゲストへ配る
/// fan-out の原料。TurnView の他フィールドは共有でよく、差があるのは state だけ)。
#[tauri::command]
pub(crate) async fn state_view_for(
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
pub(crate) async fn current_game_view(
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
pub(crate) async fn reveal_next(session: tauri::State<'_, SharedSession>) -> Result<RevealView, String> {
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが開始されていません")?;
    sess.reveal.advance();
    Ok(sess.reveal)
}

/// 全開帳 (演出オフ・設定切替の脱出口)。
#[tauri::command]
pub(crate) async fn reveal_all(session: tauri::State<'_, SharedSession>) -> Result<RevealView, String> {
    let mut guard = session.lock().await;
    let sess = guard.as_mut().ok_or("ゲームが開始されていません")?;
    sess.reveal.complete();
    Ok(sess.reveal)
}

#[cfg(test)]
mod tests {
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
}
