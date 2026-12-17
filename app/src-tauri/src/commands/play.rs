//! 1 ターンを回す — run_turn の結線・あらすじ・エピローグ・一貫性検査。

use std::path::{Path, PathBuf};

use gm_core::is_goal;
use harness::{
    advance_campaign_injected, carryover_narration, chronicle_entry, hint_fragments, resolve_recall,
    run_turn, scene_texts, Summarizer, SynopsisJob, TurnLog, TurnOutcome,
};
use llm_client::{LlmClient, UsageSink};
use tauri::Manager;

use crate::commands::files::default_log_dir;
use crate::commands::party::RevealView;
use crate::commands::saves::autosave;
use crate::map_view::map_view;
use crate::MAX_ATTEMPTS;
use crate::session::{next_scene_seq, GameSession, SharedSession};
use crate::usage::UsageState;
use crate::views::{
    bgm_for, contest_view, decision_view, effective_background, facts_policy_str, goal_view,
    log_line_view, normalize, present_characters, resolve_sustained_cg, segment_views, state_view,
    synopsis_view, beat_view, CheckView, ConsistencyFindingView, ConsistencyView, RollView,
    StatRollView, TransitionView, TurnView,
};

/// あらすじ圧縮ジョブを実行する (spec 10)。成功 = complete / 失敗 = abandon (非致命 —
/// あふれ契機は次ターン再計算、遷移契機は範囲凍結で同一リトライ)。
/// 要約は SUMMARY_LLM_* の専用 client、無ければ GM の client を共用する。
/// 失敗は `synopsis-failed` イベントで frontend にも通知する (リリースビルドは
/// コンソールが無く eprintln だけでは一般ユーザーが気づけない — 恒久失敗 =
/// 規約違反等で永遠にあらすじが作られない事態を可視化する)。
pub(crate) async fn run_synopsis_job(app: &tauri::AppHandle, sess: &mut GameSession, job: &SynopsisJob) {
    use tauri::Emitter;
    // spec 40: あらすじも語りの言語で (scenario の宣言 > UI の言語)。遷移の締めでは
    // 呼び出し側が scenario を差し替える前に呼ぶので、遷移元モジュールの宣言になる。
    let language = harness::prompt::narration_language(&sess.scenario, sess.lang);
    let req = sess.synopsis.build_request(&sess.history, job, language);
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
pub(crate) async fn write_epilogue(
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
pub(crate) async fn play_turn(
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
pub(crate) async fn play_party_turn(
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
pub(crate) fn new_session_id() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis().to_string())
        .unwrap_or_else(|_| "0".to_string())
}

/// 一貫性検査の記録先 (`app_data/logs/consistency.jsonl` 固定)。
///
/// **会話ログの保存先設定には従わせない** — 会話ログはユーザーが読む物、こちらは機械が読む物
/// (spec 30 の `usage.jsonl` と同じ線引き)。
pub(crate) fn consistency_log_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    default_log_dir(app).map(|d| d.join("consistency.jsonl"))
}

/// 検査 1 回を jsonl へ 1 行追記する。**失敗は呼び出し側が握り潰す** (計器の失敗で
/// プレイを止めない)。
pub(crate) fn append_consistency_line(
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
pub(crate) async fn run_consistency_check(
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
pub(crate) async fn do_play_turn(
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
            // spec 35 の逃げ道 (登録モデルの「台詞の話者を緩く扱う」) で地の文へ降ろした段の理由。
            // 画面には降ろした地の文 `ラベル「…」` がそのまま出る (理由は計器と CLI が見せる)。
            demoted: _,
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
            // spec 41: プレイヤーに見せた伏線の場面 (mode: scene) はビートと同じ「見せた」側の経路
            // (継続文脈 + 経緯ログ) へ。GM にだけ渡す背景 (hint) は下で pending_lore に積む。
            let scene_texts = scene_texts(&resolved);
            // 次ターンの継続文脈に持ち越す (既出情景の繰り返し防止。ビート込み)。
            // spec 35: GM への還流は id つきの書式 (段の形で思い出させる)、表示用は別に持つ。
            harness::push_recent_narration(
                &mut sess.recent_narrations,
                carryover_narration(&gm_narration, &beat_texts, &scene_texts, &checks),
                harness::recent_turns_limit(),
            );
            sess.last_display = carryover_narration(&narration, &beat_texts, &scene_texts, &checks);
            // 経緯ログに積む (GM の summary、無ければ narration 冒頭へ fallback。
            // tags/checks は engine 事実の機械タグ = retrieval の接地、spec 08-B)。
            sess.history.push(chronicle_entry(
                sess.state.turn,
                action.trim(),
                &summary,
                &narration,
                &beat_texts,
                &scene_texts,
                &tags,
                &checks,
            ));
            let beats = resolved
                .iter()
                .map(beat_view)
                .collect();
            // 次ターンの語りに織り込ませる伏線を持ち越す。
            // spec 41: hint (GM にだけ渡す背景) だけ。scene は上で継続文脈と経緯ログへ入れた。
            sess.pending_lore = hint_fragments(&resolved);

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
            let consistency_input = consistency_before.map(|(loc_before, mut snap)| {
                let moved_by_op = sess.state.location != loc_before;
                // 移動したターンは到着地の顔ぶれも「居てよい人」に足す — 出発地だけだと
                // 移動先で迎えた人の台詞が不在発話として鳴る (2026-09-23 ユーザー報告)。
                if moved_by_op {
                    harness::widen_present_for_move(&mut snap, &sess.state, &sess.scenario);
                }
                (snap, moved_by_op)
            });
            // spec 42 Phase A: 即興の設定を抜き出す (開発者モードだけ)。入力は GM が書いた語り
            // (`gm_narration` = plain_for_gm) だけ — ビート・判定の結末・想起された場面は渡さない。
            // **Jev と並行に呼んで両方を待つ** (Q8)。失敗はターンを止めず未抽出に数える。
            let claims_job = harness::prompt::dev_mode_enabled().then(|| {
                let vocab = harness::claims::ClaimVocab::from_scenario(&sess.scenario, &sess.state);
                (vocab, super::claims::extract_client(app, sess))
            });
            let turn_no = sess.state.turn;
            let consistency_fut = async {
                match consistency_input {
                    Some((snap, moved_by_op)) => {
                        run_consistency_check(
                            app,
                            &sess.session_id,
                            snap,
                            &narration,
                            moved_by_op,
                            u64::from(turn_no),
                            action.trim(),
                        )
                        .await
                    }
                    None => None,
                }
            };
            let claims_fut = async {
                match &claims_job {
                    Some((vocab, Ok(client))) => Some((
                        client.config().model.clone(),
                        harness::claims::extract_turn(client, &gm_narration, vocab, turn_no).await,
                    )),
                    Some((_, Err(e))) => Some((String::new(), Err(e.clone()))),
                    None => None,
                }
            };
            let (consistency, extracted) = tokio::join!(consistency_fut, claims_fut);
            let claims = match (claims_job, extracted) {
                (Some((vocab, _)), Some((model, result))) => {
                    Some(super::claims::record_claims(app, sess, &vocab, &model, result))
                }
                _ => None,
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
                claims,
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
            claims: None,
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
                    sess.lang,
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

#[cfg(test)]
mod tests {
    /// 【一貫性検査の記録 (spec 32 Phase A)】jsonl は**機械が読む計器**なので、
    /// 語り本文は書かない (本文は会話ログ側にある)。1 検査 1 行で追記され、
    /// findings は閾値以下も全部載る — Phase A の目的はベースライン (分布) の測定なので、
    /// 陽性だけ残すと「何ターンに 1 回鳴るか」の分母が取れない。
    #[test]
    fn consistency_jsonl_appends_one_line_without_the_narration() {
        use super::append_consistency_line;

        let dir = crate::test_support::unique_temp_dir("consistency");
        let path = dir.join("logs").join("consistency.jsonl");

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

    /// エピローグは利用量ログに `epilogue` で載り、GM の client の計器 (キャッシュの警告・
    /// コンテキストの使用率) に混ざらない (2026-12-01)。旧形は GM の client で書いていたので
    /// `gm` に記録され、結末を見直した夜の「毎ターン後の 7k」をログから見分けられなかった。
    /// 本物の HTTP を 1 往復通す (偽の応答を返すローカルサーバ)。
    #[tokio::test]
    async fn epilogue_is_logged_under_its_own_role_and_leaves_gm_counters_alone() {
        use llm_client::{LlmClient, LlmConfig, UsageEvent, UsageSink};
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
            language: gm_core::Lang::Ja,
        };

        let text = super::write_epilogue(&gm, Some(sink), &req).await.expect("エピローグが返る");
        assert_eq!(text, "そして二人は島を出た。");
        assert_eq!(*seen.lock().unwrap(), vec!["epilogue".to_string()], "利用量ログの役割");
        let stat = gm.cache_stat();
        assert_eq!(stat.total_requests, 0, "GM の client の計器に数えない");
        assert_eq!(stat.last_prompt, 0, "コンテキストの使用率をエピローグの入力で上書きしない");
    }

    /// 【一度きりの持ち越しは受理されたときだけ入れ替える (2026-11-24)】発火で想起した伏線
    /// (memoria) と直前の判定の結果は、次の 1 ターンにだけ GM へ渡す。`do_play_turn` は run_turn の
    /// **前に**取り出して空にしていたので、その 1 ターンが却下 (全試行の失敗) か LLM の失敗で
    /// 終わると、どちらも二度と GM に届かなかった (直前の語りの 2026-09-13 と同じ形)。
    /// GameSession と AppHandle はテストで組めないので、ここは形の表明: 取り出さずに借用で渡し、
    /// 入れ替えるのは受理の腕の中だけ。
    #[test]
    fn one_turn_carryovers_survive_a_rejected_turn() {
        let src = include_str!("play.rs");
        let start = src.find("async fn do_play_turn(").expect("do_play_turn がある");
        // 本体は列 0 の閉じ括弧まで (行で切る — 作業ツリーの改行が CRLF でも同じに切れる)。
        let body: String =
            src[start..].lines().take_while(|l| *l != "}").collect::<Vec<_>>().join("\n");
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
}
