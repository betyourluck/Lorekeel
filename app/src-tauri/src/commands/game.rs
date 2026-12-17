//! ゲームの開始と再開・既成事実 (spec 20) の編集・アセットの解決とゲスト参加。

use std::path::{Path, PathBuf};

use gm_core::{Lang, Scenario, PLAYER};
use harness::{
    is_campaign_entry, load_campaign_package, load_lore, load_module_injected, load_package,
    load_session, read_manifest, resolve_asset, AssetKind, Campaign, CampaignMemory, ModuleId,
    PackageManifest, SavedContent, SessionSave, Synopsis, SAVE_VERSION,
};
use llm_client::{LlmClient, LlmConfig};
use serde::Serialize;
use tauri::Manager;

use crate::{lang_from_env, normalize_path, repo_root, resolve_seed, DEFAULT_PACKAGE};
use crate::commands::party::RevealView;
use crate::commands::play::new_session_id;
use crate::commands::saves::{autosave, autosave_path, refs_root, resolve_pkg_dir};
use crate::map_view::map_view;
use crate::session::{next_scene_seq, GameSession, GuestAssetRoot, SharedSession};
use crate::update;
use crate::usage::UsageState;
use crate::views::{
    background_for, bgm_for, cast_view, contest_view, decision_view, fact_views, facts_policy_str,
    log_line_view, normalize, present_characters, scenario_warnings, state_view, synopsis_view,
    FactView, GameView, ResumeView,
};

/// [`open_package`] の戻り値: (package root, 開始 scenario, campaign(単発は None), 現在 module,
/// manifest, 警告)。clippy type_complexity 回避の別名 (呼び出し側のタプル分解は透過で無改修)。
pub(crate) type OpenedPackage = (PathBuf, Scenario, Option<Campaign>, ModuleId, PackageManifest, Vec<String>);

/// パッケージを開く共通部 (new_game / resume_game): scope 許可 + entry 分岐ロード + 注入。
/// `module` 指定で campaign のそのモジュールを開く (再開用。単発パッケージでは無視)。
pub(crate) fn open_package(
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
pub(crate) async fn new_game(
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
        claims: Default::default(),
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
pub(crate) async fn resume_from_file(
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
pub(crate) fn package_content_hash(package_path: String) -> Option<String> {
    update::read_source_meta(&resolve_pkg_dir(&package_path)).map(|m| m.content_hash)
}

/// オートセーブから再開する (spec 07 Phase C)。実体は [`restore_session`]。
#[tauri::command]
pub(crate) async fn resume_game(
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
pub(crate) async fn restore_session(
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
        claims: save.claims,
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
pub(crate) fn session_save_of(sess: &GameSession) -> SessionSave {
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
        claims: sess.claims.clone(),
    }
}

// =============================================================================
// 既成事実 (spec 20) — ユーザー専権の編集 (追加・編集・削除)。成功後は即時 autosave
// (眺めるだけで消える事故を防ぐ)。GM 提案の採否は play_turn 側 (apply_gm_facts)。
// =============================================================================

/// 既成事実編集コマンドの戻り: 更新後の全量 (スコア降順) + 満杯 add で押し出された行 (トースト用)。
#[derive(Serialize)]
pub(crate) struct FactsOpView {
    pub(crate) facts: Vec<FactView>,
    pub(crate) evicted: Option<String>,
}

#[tauri::command]
pub(crate) async fn facts_add(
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
pub(crate) async fn facts_edit(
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
pub(crate) async fn facts_delete(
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
// アセットの解決とゲスト参加 (spec 23 Phase A)
// =============================================================================

/// アセット ID → 絶対パス解決 (spec 23 Phase A)。DTO は ID を運び、各クライアントが
/// **自分の**ローカルパッケージで解決する (transport seam の外 — ホストへ問い合わせない。
/// ゲストは自分のコピーで解決する Multiplayer 契約 asset_wire の実装)。
/// 検証 (トラバーサル遮断・実在確認) は harness::resolve_asset がそのまま担う。
/// 不在/不正 ID は None = frontend は表示スキップ (プレイ継続)。
#[tauri::command]
pub(crate) async fn resolve_asset_path(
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
pub(crate) async fn begin_guest_session(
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
