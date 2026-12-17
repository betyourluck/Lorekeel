//! `play` — 実クラウド LLM での通しプレイ CLI。
//!
//! `LlmClient` を [`DeltaProposer`](harness::DeltaProposer) として配線し、密室脱出を回す。
//! **ネットワーク必須**ゆえ単体テスト対象外。ここが核心的未知の測定器:
//! 「LLM がエンジンの制約内で構造化出力を出し続けられるか」を実地で観る。
//!
//! 使い方:
//! ```text
//! # .env に LLM_API_KEY を設定してから
//! cargo run -p harness --bin play                          # 既定シナリオ (対話)
//! cargo run -p harness --bin play scenarios/foo.yaml       # 単一シナリオ指定
//! cargo run -p harness --bin play --campaign campaigns/escape.yaml  # キャンペーン (複数モジュール通し)
//! cargo run -p harness --bin play --package packages/escape        # パッケージ (player/globals/world 注入込み)
//! cargo run -p harness --bin play --resume kataribe_autosave.yaml   # セーブから再開 (spec 07)
//! cargo run -p harness --bin play --save my_save.yaml               # オートセーブ先の指定 (既定 kataribe_autosave.yaml)
//! cargo run -p harness --bin play --seed 42                         # seed 固定 (テスト/再現用。省略時は毎回変わる)
//! cargo run -p harness --bin play < actions.txt            # 台本を流し込む
//! cargo run -p harness --bin play -- --package packages/x --seed 42 --save tmp.yaml --observe out.jsonl < script.txt
//!                                                          # spec 35 Phase E の計器 (1 ターン 1 行)
//!
//! # 検分 (API キー不要・LLM 呼び出しゼロ)。生成 → 検める のループ用。
//! cargo run -p harness --bin play -- lint packages/xxx
//! cargo run -p harness --bin play -- lint packages/*        # 複数まとめて
//!
//! # AI でパッケージを組む (spec 38)。既定はディスクに書かない。
//! cargo run -p harness --bin play -- build packages/xxx "キャラを 2 人と場面を 1 つ足して" [--plan-only] [--write] [--report r.json]
//! ```
//!
//! キャンペーンモードでは goal 到達ごとに [`advance_campaign_with`](harness::advance_campaign_with)
//! が発火 GoalId で次モジュールを選び、状態を持ち越して骨格を差し替える (reached→transition の
//! 結線、PoC-2c)。`--package` は entry が campaign.yaml のパッケージ (キャンペーン形式) も読み、
//! 遷移先のモジュールにも package の player/globals/world を注入する (GUI と同じ経路)。

use std::error::Error;
use std::io::{self, BufRead, Write};

use std::path::{Path, PathBuf};

use gm_core::{GameState, Lang, Scenario};
use harness::{
    inject_cast, load_campaign, load_lore, load_module, resolve_recall, run_turn, Campaign,
    PackageManifest, Summarizer, TurnOutcome,
};
use llm_client::{LlmClient, LlmConfig};

mod build_cmd;
mod observe;

/// 既定シナリオ (cwd 非依存: crate からの相対で解決)。houkago は fixtures 移設済。
const DEFAULT_SCENARIO: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/houkago/scenarios/classroom.yaml");
/// 1 ターンあたりの再生成上限。
const MAX_ATTEMPTS: u32 = 4;

/// 却下理由の表示言語。`LOREKEEL_LANG=en` (旧 `KATARIBE_LANG` も可) で英語、既定は日本語。
fn lang_from_env() -> Lang {
    match harness::env_var("LANG").as_deref() {
        Some("en") | Some("En") | Some("EN") => Lang::En,
        _ => Lang::Ja,
    }
}
/// 初期 RNG seed を決める。既定は**毎ゲーム変える** (時刻由来) — 固定 seed だと配役
/// (role_assignment) も出目列も毎回同一になる (実プレイ発見: 主人公が常に占い師)。
/// 再現したい時は `LOREKEEL_SEED=42` で固定 (seed は RngState に保存されセーブにも残る)。
fn resolve_seed() -> u64 {
    if let Some(v) = harness::env_var("SEED") {
        if let Ok(n) = v.trim().parse::<u64>() {
            return n;
        }
    }
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(42)
}
/// オートセーブの既定パス (spec 07)。`--save <path>` で変更可。
const DEFAULT_SAVE: &str = "kataribe_autosave.yaml";

/// `--key <value>` 形式の引数を取り出す (無ければ None、値欠落は Err)。
fn take_flag_value(args: &mut Vec<String>, key: &str) -> Result<Option<String>, String> {
    match args.iter().position(|a| a == key) {
        Some(i) if i + 1 < args.len() => {
            let v = args.remove(i + 1);
            args.remove(i);
            Ok(Some(v))
        }
        Some(_) => Err(format!("{key} の後に値を指定してください")),
        None => Ok(None),
    }
}

/// `play lint <path>...` — パッケージ / シナリオの静的検分 (**API キー不要・LLM 呼び出しゼロ**)。
///
/// 生成 → 検分のループ用。`package_spec.md` を渡して LLM に書かせる流儀では、
/// 従来これを見る唯一の経路が「アプリに入れて新しいゲームを始める」(開幕の ⚠) で、
/// キーとターンを 1 回消費していた。
///
/// 終了コードは **errors があるときだけ 1** (警告は 0)。スクリプトで束ねて回すため。
fn run_lint(paths: &[String]) -> Result<(), Box<dyn Error>> {
    if paths.is_empty() {
        eprintln!("使い方: play lint <パッケージのフォルダ | シナリオの .yaml> ...");
        std::process::exit(2);
    }
    let (mut errors, mut warnings) = (0usize, 0usize);
    for p in paths {
        let report = harness::inspect(Path::new(p));
        println!("── {}", report.target);
        for e in &report.errors {
            println!("  ✗ {e}");
        }
        for w in &report.warnings {
            println!("  ⚠ {w}");
        }
        if report.is_clean() {
            println!("  ✓ 問題なし");
        }
        errors += report.errors.len();
        warnings += report.warnings.len();
    }
    println!("\n合計: エラー {errors} / 警告 {warnings}");
    // **緑は「読める」であって「遊べる」ではない** — validate も lints も各機構を単独で
    // 検査するので、独立に正しい機構どうしの相互作用は捕まらない (2026-07-09 の実例:
    // 同じフラグへの flag_hints + hidden_flags で真エンドが到達不能。validate は無反応)。
    // ここを黙ると「緑だから遊べる」と読まれるので、毎回言う。
    if errors == 0 {
        println!("※ 静的検査が通っても遊べるとは限りません — 各ゴールへの到達経路は手でたどってください");
        println!("  (機構どうしの相互作用による到達不能は、原理的にこの検査では捕まりません)");
    }
    if errors > 0 {
        std::process::exit(1);
    }
    Ok(())
}

/// あらすじ圧縮ジョブを実行する (spec 10)。成功 = complete / 失敗 = abandon (非致命 —
/// あふれ契機は次ターン再計算、遷移契機は範囲凍結で同一リトライ)。
/// 要約は SUMMARY_LLM_* の専用 client、無ければ GM の client を共用する。
/// `language` は語りの言語 (spec 40。`prompt::narration_language` で解決済み)。
async fn run_synopsis_job(
    summary_client: Option<&LlmClient>,
    gm_client: &LlmClient,
    synopsis: &mut harness::Synopsis,
    history: &[harness::TurnLog],
    job: &harness::SynopsisJob,
    language: Lang,
) {
    let req = synopsis.build_request(history, job, language);
    let result = match summary_client {
        Some(s) => s.summarize(&req).await,
        None => gm_client.summarize(&req).await,
    };
    match result {
        Ok(text) => synopsis.complete(job, &text),
        Err(e) => {
            eprintln!("[警告] あらすじ要約に失敗 (プレイは続行し後で再試行): {e}");
            synopsis.abandon(job, history);
        }
    }
}

/// エピローグ (spec 11)。到達 goal に epilogue_prompt があれば GM の client で 1 回生成して
/// 表示する (終端の呼び出し側 = ここが発火可否の最終判定)。失敗は skip — 結末文 + バナーの
/// 従来表示へフォールバック (非致命)。
async fn print_epilogue(
    client: &LlmClient,
    scenario: &Scenario,
    state: &gm_core::GameState,
    synopsis: &harness::Synopsis,
    history: &[harness::TurnLog],
    last_narration: &str,
    lang: Lang,
) {
    let Some(goal) = scenario.reached_goal(state) else { return };
    if !goal.epilogue_prompt.as_deref().is_some_and(|p| !p.trim().is_empty()) {
        return;
    }
    println!("  （エピローグを紡いでいます…）");
    let req = harness::build_epilogue_request(
        scenario,
        goal,
        &synopsis.entries,
        history,
        last_narration,
        lang,
    );
    match harness::generate_epilogue(client, &req).await {
        Ok(text) => println!("\n―― エピローグ ――\n{}", text.replace("\\n", "\n")),
        Err(e) => eprintln!("[警告] エピローグ生成に失敗 (結末文で幕): {e}"),
    }
}

/// spec 29 `play edit`: AI 編集を CLI で回す — **GUI と同じ道具・同じループ・同じ素材**
/// (`harness::edit_tools::EditSession` + `harness::edit_assist::run_edit_loop`)。
///
/// ```text
/// play edit <パッケージのフォルダ> <相対パス> <指示…> [--write]
/// ```
/// 既定は**ディスクに書かない** (差分・報告・診断を表示するだけ = GUI の「未保存で差し替える」に
/// 相当)。`--write` で原子書き込み (改行コードは元のまま)。モデルは `EDITOR_LLM_*` > `LLM_*`。
/// 終了コード: 0 = 通った / 1 = 診断 error が残った・打ち切られた / 2 = 使い方。
async fn run_edit(args: &[String]) -> Result<(), Box<dyn Error>> {
    use harness::edit_assist as ea;
    let write = args.iter().any(|a| a == "--write");
    let rest: Vec<&String> = args.iter().filter(|a| a.as_str() != "--write").collect();
    if rest.len() < 3 {
        eprintln!("使い方: play edit <パッケージのフォルダ> <相対パス (例 scenarios/main.yaml)> <指示…> [--write]");
        std::process::exit(2);
    }
    let root = PathBuf::from(rest[0]);
    let rel = rest[1].as_str();
    let instruction = rest[2..].iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ");
    let entries = harness::editor::list_files(&root);
    let Some(kind) = harness::edit_tools::kind_of(&entries, rel) else {
        eprintln!("`{rel}` は編集対象の一覧にありません。編集できるのは各フォルダ直下の YAML:");
        for e in &entries {
            eprintln!("  - {}", e.rel_path);
        }
        std::process::exit(2);
    };
    let files: Vec<String> = entries.iter().map(|e| e.rel_path.clone()).collect();
    let path = harness::editor::resolve_in_root(&root, rel)?;
    let raw_text = std::fs::read_to_string(&path)?;
    // GUI と同じく内部は LF (CRLF は書き戻しで戻す)。
    let crlf = raw_text.contains("\r\n");
    let initial = raw_text.replace("\r\n", "\n");
    let vocab = harness::editor_vocab::build_vocabulary(&root);
    let req = ea::EditRequest {
        kind: kind.clone(),
        target_rel: rel.to_string(),
        files: files.clone(),
        keys_table: harness::edit_tools::keys_table(&vocab, &kind),
        ids_table: harness::edit_tools::ids_table(&vocab),
        instruction,
        initial_text: initial.clone(),
    };
    let base = LlmConfig::from_env()?;
    let config = LlmConfig::editor_from_env(&base)?.unwrap_or(base);
    eprintln!("[編集] {} / model={} / 対象={rel} ({kind})", config.base_url, config.model);
    let client = LlmClient::new(config)?.with_role("editor");
    let mut session = harness::edit_tools::EditSession::new(&root, rel, &kind, files, &initial);
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let t0 = std::time::Instant::now();
    let out = ea::run_edit_loop(
        &client,
        ea::build_messages(&req),
        ea::tool_specs(),
        &mut session,
        &initial,
        &cancel,
        &mut |l| eprintln!("  > {l}"),
    )
    .await?;
    if out.changed {
        println!("{}", harness::edit_tools::unified_diff(rel, &initial, &out.text));
    } else {
        println!("(本文は変わっていません)");
    }
    println!("報告: {}", out.summary);
    for d in &out.diagnostics {
        let at = match (d.line, &d.path) {
            (Some(l), _) => format!(" (行 {l})"),
            (None, Some(p)) => format!(" ({p})"),
            _ => String::new(),
        };
        println!("  [{}]{at} {}", d.severity, d.message);
    }
    if let Some(s) = out.stopped {
        println!("打ち切り: {s:?}");
    }
    eprintln!(
        "[編集] {:.1}s / {} 周 / 入力 {} tok (キャッシュ {}) / 出力 {} tok",
        t0.elapsed().as_secs_f32(),
        out.iterations,
        out.prompt_tokens,
        out.cache_read,
        out.completion_tokens
    );
    if out.changed {
        if write {
            let text = if crlf { out.text.replace('\n', "\r\n") } else { out.text.clone() };
            harness::editor::atomic_write(&path, &text)?;
            println!("書き込みました: {}", path.display());
        } else {
            println!("(ディスクには書いていません。書くなら --write)");
        }
    }
    let failed = out.stopped.is_some() || out.diagnostics.iter().any(|d| d.severity == "error");
    if failed {
        std::process::exit(1);
    }
    Ok(())
}

/// `parent/parent` を repo root とみなす (scenarios/ campaigns/ characters/ memoria/ の親)。
fn root_of(path: &str) -> PathBuf {
    Path::new(path)
        .parent()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    // .env を読み込む (アプリ入口の責務。LlmConfig::from_env は env を読むだけ)。
    dotenvy::dotenv().ok();

    // `lint` は **設定の解決より前**に分岐する — 検分に API キーは要らない。
    // ここを下げると「キーが無いと自分の書いたシナリオも検められない」ことになり、
    // 生成 → 検分のループが回らなくなる (この機能の存在意義そのもの)。
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.first().map(String::as_str) == Some("lint") {
        return run_lint(&raw[1..]);
    }
    // spec 29 Phase B: 作者向け仕様の断片から、型で機械生成した Gate / op の列挙 (`spec-vocab`) と
    // サイト版 package_spec.md の連結 (`spec-assemble`) を stdout へ。どちらも LLM 呼び出しゼロ。
    if raw.first().map(String::as_str) == Some("edit") {
        return run_edit(&raw[1..]).await;
    }
    // spec 38 Phase B: 複数ファイルを計画して 1 つずつ書く (既定はディスクに書かない)。
    if raw.first().map(String::as_str) == Some("build") {
        return build_cmd::run(&raw[1..]).await;
    }
    match raw.first().map(String::as_str) {
        Some("spec-vocab") => {
            print!("{}", harness::package_spec::vocab_markdown());
            return Ok(());
        }
        Some("spec-assemble") => {
            print!("{}", harness::package_spec::assemble());
            return Ok(());
        }
        _ => {}
    }

    let lang = lang_from_env();

    // --- 設定 ---
    let config = match LlmConfig::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            eprintln!("→ .env.example を .env にコピーし、LLM_API_KEY を設定してください。");
            std::process::exit(1);
        }
    };
    eprintln!("[接続] {} / model={}", config.base_url, config.model);
    // mut: シナリオ確定後に判定様式 (spec 16) の除外 op を設定する。
    let mut client = LlmClient::new(config)?.with_role("gm");

    // --- シナリオ / キャンペーン / パッケージ / 再開 ---
    // `--campaign <path>` でキャンペーンモード、`--package <dir>` でパッケージモード
    // (player/globals/world を entry シナリオへ注入 = GUI と同じ経路)、
    // `--resume <file>` でセーブから再開 (content 参照から起動形を再構成)、
    // それ以外は単一シナリオ (第1引数 or 既定)。
    let mut args: Vec<String> = std::env::args().skip(1).collect();

    // `--save <path>` はどのモードにも重ねられる (オートセーブ先。既定 DEFAULT_SAVE)。
    let save_path = match args.iter().position(|a| a == "--save") {
        Some(i) if i + 1 < args.len() => {
            let p = args.remove(i + 1);
            args.remove(i);
            PathBuf::from(p)
        }
        Some(i) => {
            args.remove(i);
            PathBuf::from(DEFAULT_SAVE)
        }
        None => PathBuf::from(DEFAULT_SAVE),
    };

    // spec 10: 要約モデルの別指定。優先順位 = 引数 > .env の SUMMARY_LLM_* > GM 設定共用。
    // 引数は env へ写すだけ (summary_from_env が一元解決)。app_data は探さない (app 専用)。
    if let Some(v) = take_flag_value(&mut args, "--summary-model")? {
        std::env::set_var("SUMMARY_LLM_MODEL", v);
    }
    if let Some(v) = take_flag_value(&mut args, "--summary-base-url")? {
        std::env::set_var("SUMMARY_LLM_BASE_URL", v);
    }
    // spec 35 Phase E: `--observe <path.jsonl>` で 1 ターン 1 行の計器を追記する (提案の形・
    // 却下の理由・段の内訳)。台本の行頭の `[P1]` は計器のときだけ印として外す。
    let observe_path: Option<PathBuf> = take_flag_value(&mut args, "--observe")?.map(PathBuf::from);
    let summary_client: Option<LlmClient> = match LlmConfig::summary_from_env(client.config())? {
        Some(c) => {
            eprintln!("[あらすじ要約] {} / model={}", c.base_url, c.model);
            Some(LlmClient::new(c)?.with_role("summary"))
        }
        None => None,
    };

    // `--seed <N>` で新規開始の seed を固定 (テスト/再現用)。台本テストが env より明示的に書ける。
    // 優先順位: --seed 引数 > LOREKEEL_SEED env > 時刻エントロピー (resolve_seed)。
    let seed_arg: Option<u64> = match args.iter().position(|a| a == "--seed") {
        Some(i) if i + 1 < args.len() => {
            let v = args.remove(i + 1);
            args.remove(i);
            match v.trim().parse::<u64>() {
                Ok(n) => Some(n),
                Err(_) => return Err(format!("--seed の値が数値でない: {v}").into()),
            }
        }
        Some(_) => return Err("--seed の後に数値を指定してください".into()),
        None => None,
    };

    // セーブから再開するなら、content 参照で起動形 (campaign/package/scenario) を選び直す。
    let resume_save: Option<harness::SessionSave> =
        if args.first().map(String::as_str) == Some("--resume") {
            let p = args
                .get(1)
                .ok_or("--resume の後にセーブファイルのパスを指定してください")?;
            let save = harness::load_session(Path::new(p))?;
            eprintln!("[再開] {} (turn {})", p, save.state.turn);
            Some(save)
        } else {
            None
        };

    // 起動形の解決: resume 時はセーブの content、通常時は引数から。
    let (campaign_arg, package_arg, scenario_arg): (Option<String>, Option<String>, Option<String>) =
        match &resume_save {
            Some(save) => match &save.content {
                harness::SavedContent::Campaign { path } => (Some(path.clone()), None, None),
                harness::SavedContent::Package { path } => (None, Some(path.clone()), None),
                harness::SavedContent::Scenario { path } => (None, None, Some(path.clone())),
            },
            None => match args.first().map(String::as_str) {
                Some("--campaign") => (
                    Some(
                        args.get(1)
                            .ok_or("--campaign の後に campaign file のパスを指定してください")?
                            .clone(),
                    ),
                    None,
                    None,
                ),
                Some("--package") => (
                    None,
                    Some(
                        args.get(1)
                            .ok_or("--package の後に package フォルダのパスを指定してください")?
                            .clone(),
                    ),
                    None,
                ),
                Some(p) => (None, None, Some(p.to_string())),
                None => (None, None, Some(DEFAULT_SCENARIO.to_string())),
            },
        };

    // オートセーブに刻む content 参照 (再開時の再ロード元)。
    let content_ref: harness::SavedContent = if let Some(p) = &campaign_arg {
        harness::SavedContent::Campaign { path: p.clone() }
    } else if let Some(p) = &package_arg {
        harness::SavedContent::Package { path: p.clone() }
    } else {
        harness::SavedContent::Scenario {
            path: scenario_arg.clone().unwrap_or_default(),
        }
    };
    let observe_package = match &content_ref {
        harness::SavedContent::Campaign { path }
        | harness::SavedContent::Package { path }
        | harness::SavedContent::Scenario { path } => path.clone(),
    };
    let mut package_version = String::new();

    // 5 つ目 = キャンペーン形式のパッケージの manifest。遷移先モジュールへの注入に使う
    // (`--campaign` と単発は None = 従来どおり注入なしの遷移 / 遷移なし)。
    let (campaign, mut current_module, mut scenario, root, campaign_manifest): (
        Option<Campaign>,
        Option<String>,
        Scenario,
        PathBuf,
        Option<PackageManifest>,
    ) = if let Some(camp_path) = &campaign_arg {
        let camp = load_campaign(Path::new(camp_path))?;
        let root = root_of(camp_path);
        // 再開時はセーブに刻まれたモジュールから (無ければ開始モジュール)。
        let start = resume_save
            .as_ref()
            .and_then(|s| s.module.clone())
            .unwrap_or_else(|| camp.start.clone());
        let scen = load_module(&camp, &root, &start)?;
        eprintln!("[キャンペーン] {} / モジュール={start}", camp.title);
        (Some(camp), Some(start), scen, root, None)
    } else if let Some(dir) = &package_arg {
        let root = PathBuf::from(dir);
        // entry が campaign.yaml なら開始モジュール (再開時はセーブのモジュール) を注入込みで、
        // 単発なら entry シナリオを読む (GUI の open_package と同じ分岐)。
        let resume_module = resume_save.as_ref().and_then(|s| s.module.as_deref());
        let loaded = harness::open_package_dir(&root, resume_module)?;
        match &loaded.module {
            Some(m) => eprintln!("[パッケージ] {} / モジュール={m}", loaded.manifest.title),
            None => eprintln!("[パッケージ] {}", loaded.manifest.title),
        }
        // 版不一致は警告のみ (typo 修正でセーブが全滅しないよう拒否しない)。
        if let Some(save) = &resume_save {
            if save.package_version != loaded.manifest.version {
                eprintln!(
                    "[警告] package の版がセーブ時 ({}) と異なる ({})。content 変更により整合しない可能性",
                    save.package_version, loaded.manifest.version
                );
            }
        }
        package_version = loaded.manifest.version.clone();
        let manifest = loaded.campaign.is_some().then(|| loaded.manifest.clone());
        (loaded.campaign, loaded.module, loaded.scenario, root, manifest)
    } else {
        let scenario_path = scenario_arg.unwrap_or_else(|| DEFAULT_SCENARIO.to_string());
        let yaml = std::fs::read_to_string(&scenario_path)
            .map_err(|e| format!("シナリオを読めません ({scenario_path}): {e}"))?;
        let mut scen = Scenario::from_yaml(&yaml)?;
        let root = root_of(&scenario_path);
        // シナリオが cast 宣言した外部キャラだけを注入する。
        inject_cast(&mut scen, &root.join("characters"))?;
        (None, None, scen, root, None)
    };

    // 伏線 lore (root の隣の memoria/) をロード。トリガー発火点で recall する (memoria_bridge)。
    let lore = load_lore(&root.join("memoria"))?;
    eprintln!("[伏線] {} 件ロード", lore.len());

    // 判定様式 (spec 16): 盤面が使わない判定 op を schema から落とす (GUI と同経路)。
    // campaign 遷移時は遷移先モジュールで再設定する (mut のまま保持)。
    client.set_excluded_ops(harness::excluded_check_ops(&scenario));

    // 初期 stat (HP/STR 等) をシナリオから読んで状態を作る。再開時はセーブの正本をそのまま使う。
    let mut state = match &resume_save {
        Some(save) => save.state.clone(),
        None => {
            let seed = seed_arg.unwrap_or_else(resolve_seed);
            eprintln!("[seed] {seed} (再現するには --seed {seed})");
            scenario.initial_state(seed)
        }
    };

    // あらすじ (spec 10)。再開時はセーブから復元 (凍結リトライ範囲込み)。
    let mut synopsis: harness::Synopsis =
        resume_save.as_ref().map(|s| s.synopsis.clone()).unwrap_or_default();

    // 既成事実 (spec 20)。**編集は GUI 専用** (CLI からは読むだけ) — セーブから復元して
    // prompt へ注入し、autosave にそのまま書き戻す。
    let facts_list: Vec<harness::FactEntry> =
        resume_save.as_ref().map(|s| s.facts.clone()).unwrap_or_default();
    // 即興の設定の台帳 (spec 42)。抽出は GUI の開発者モードだけ — CLI は増やさず、セーブにそのまま
    // 書き戻す (GUI のセーブを CLI で続けても台帳を失わない)。
    let claims_ledger: harness::claims::ClaimLedger =
        resume_save.as_ref().map(|s| s.claims.clone()).unwrap_or_default();

    // --- 開幕描写 ---
    println!("=== {} ===", scenario.title);
    if let Some(loc) = scenario.location(&state.location) {
        println!("{}\n", loc.description);
    }
    if let Some(save) = &resume_save {
        println!("── セーブから再開 (turn {}) ──", save.state.turn);
        if !synopsis.entries.is_empty() {
            println!("（これまでのあらすじ）");
            for e in &synopsis.entries {
                println!("◆ {} — {}", e.title, e.text);
            }
            println!();
        }
        if !save.last_narration.is_empty() {
            println!("（前回までの語り）\n{}\n", save.last_narration);
        }
    }
    println!("(行動を入力。Ctrl-D / Ctrl-Z で終了)\n");
    eprintln!("[オートセーブ] {}", save_path.display());
    let mut observe_out: Option<std::fs::File> = match &observe_path {
        Some(p) => {
            let f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
                .map_err(|e| format!("--observe の出力先を開けません ({}): {e}", p.display()))?;
            eprintln!("[計器] {} (spec 35 Phase E)", p.display());
            Some(f)
        }
        None => None,
    };
    let mut observe_index = 0usize;

    // --- ターンループ ---
    let stdin = io::stdin();
    let mut lines = stdin.lock().lines();
    // 直前ターンの発火で recall された伏線。次ターンの語りに織り込ませる (memoria_bridge, 輪の閉じ)。
    // 語りの継続性 (pending_*/last_narration/history) も再開時はセーブから戻す —
    // state だけでは「経緯を忘れる GM」に戻る (chronicle は state と独立の第二チャネル)。
    let mut pending_lore: Vec<harness::MemoryFragment> =
        resume_save.as_ref().map(|s| s.pending_lore.clone()).unwrap_or_default();
    // 直前ターンの技能判定の結果。次ターンの語りに還流する (出目は apply 後確定)。
    let mut pending_checks: Vec<gm_core::CheckOutcome> =
        resume_save.as_ref().map(|s| s.pending_checks.clone()).unwrap_or_default();
    // 直前ターンの語り。次ターンに「続く情景」として渡し、既出描写の繰り返しを防ぐ (継続性)。
    let recent_limit = harness::recent_turns_limit();
    let mut recent_narrations: Vec<String> =
        resume_save.as_ref().map(|s| s.recent_narrations_seeded()).unwrap_or_default();
    // spec 35: 表示用の直前の語り (セーブの last_narration・エピローグの素材)。recent_narrations は
    // GM へ還流する書式 (台詞に id つき) なので、表示用は別に持つ。
    let mut last_display: String =
        resume_save.as_ref().map(|s| s.last_narration.clone()).unwrap_or_default();
    // 経緯ログ (chronicle)。GM の書く summary を蓄積し「これまでの経緯」として還流する (中期記憶)。
    let mut history: Vec<harness::TurnLog> =
        resume_save.as_ref().map(|s| s.history.clone()).unwrap_or_default();
    // campaign の場所フラグ記憶 (spec 02)。再訪したモジュールで persistent フラグを復元する。
    let mut campaign_memory = resume_save
        .as_ref()
        .map(|s| s.campaign_memory.clone())
        .unwrap_or_default();
    loop {
        // オートセーブ (spec 07): 受理ターンと campaign 遷移が全て確定したこの地点で書く。
        // turn 0 (未プレイ) では書かない — 既存セーブを起動しただけで潰さないため。
        if state.turn > 0 {
            let save = harness::SessionSave {
                version: harness::SAVE_VERSION,
                content: content_ref.clone(),
                package_version: package_version.clone(),
                module: current_module.clone(),
                state: state.clone(),
                campaign_memory: campaign_memory.clone(),
                history: history.clone(),
                last_narration: last_display.clone(),
                recent_narrations: recent_narrations.clone(),
                pending_checks: pending_checks.clone(),
                pending_lore: pending_lore.clone(),
                facts: facts_list.clone(),
                synopsis: synopsis.clone(),
                // CLI は背景を描かないので持続 CG を持たない (GUI 専用の提示層状態)。
                sustained_cg: None,
                // CLI は終幕のターンで break するので、終幕後のセーブ自体を書かない
                // (エピローグの保存は GUI だけ。2026-09-19)。
                epilogue: None,
                claims: claims_ledger.clone(),
            };
            if let Err(e) = harness::save_session(&save_path, &save) {
                // 救済機構がセッション本体を殺さない: 警告して続行。
                eprintln!("[警告] オートセーブ失敗: {e}");
            }
        }

        print!("> ");
        io::stdout().flush().ok();

        let action = match lines.next() {
            Some(Ok(l)) if !l.trim().is_empty() => l,
            Some(Ok(_)) => continue, // 空行はスキップ
            Some(Err(e)) => return Err(e.into()),
            None => break, // EOF
        };
        // spec 35 Phase E: 台本の印は計器のときだけ外す (通常のプレイでは行をそのまま行動にする)。
        let (tag, action_text) = if observe_out.is_some() {
            let (t, a) = observe::split_tag(action.trim());
            (t, a.to_string())
        } else {
            (None, action.trim().to_string())
        };
        observe_index += 1;
        let loc_before = state.location.clone();
        let usage_before = client.usage_ledger();
        // 計器が無効なら記録せず素通しする (本番のループは変えない)。
        let recorder = observe::Recorder::new(&client, observe_out.is_some());

        let outcome = run_turn(
            &recorder,
            &mut state,
            &scenario,
            &action_text,
            MAX_ATTEMPTS,
            lang,
            &pending_lore,    // 前ターンの伏線を注入
            &pending_checks,  // 前ターンの判定結果を注入
            &recent_narrations, // 直前 K ターンの語りを継続文脈として注入 (繰り返し防止)
            &history,         // 経緯ログ (中期記憶)。過去ターンの要約を還流
            &synopsis.entries, // あらすじ (長期の物語記憶、spec 10)
            &facts_list,           // 既成事実 (ピン留めの覚え書き、spec 20)
            &[],              // 多人数プレイは GUI 専用 (spec 23)。CLI は常に単騎
        )
        .await;
        let proposals = recorder.into_proposals();
        if let Some(out) = observe_out.as_mut() {
            let after = client.usage_ledger();
            let record = observe::turn_record(
                observe::TurnMeta {
                    model: &client.config().model,
                    package: &observe_package,
                    index: observe_index,
                    tag,
                    turn: state.turn,
                    moved: state.location != loc_before,
                    usage: (
                        after.requests.saturating_sub(usage_before.requests),
                        after.prompt_tokens.saturating_sub(usage_before.prompt_tokens),
                        after.completion_tokens.saturating_sub(usage_before.completion_tokens),
                    ),
                },
                &outcome,
                proposals,
            );
            // 計器の失敗はプレイを止めない (警告だけ)。
            match serde_json::to_string(&record) {
                Ok(line) => {
                    if let Err(e) = writeln!(out, "{line}") {
                        eprintln!("[警告] 計器の書き込み失敗: {e}");
                    }
                }
                Err(e) => eprintln!("[警告] 計器の記録を組めません: {e}"),
            }
        }
        // 伏線と判定結果は受理されたときだけ入れ替える (下の Accepted の腕)。却下と LLM の失敗では
        // ターンが進んでいないので、同じものを次の試みにも渡す (2026-11-24 まではここで空にしていた)。
        match outcome {
            Ok(TurnOutcome::Accepted {
                narration,
                gm_narration,
                segments: _,
                demoted,
                summary,
                rolls,
                checks,
                stat_rolls,
                fired,
                attempts,
                retries,
                tags,
            }) => {
                // 注入済みの伏線は捨て、このターンの発火で詰め直す (判定結果は下で入れ替える)。
                pending_lore = Vec::new();
                // literal `\n` を実改行へ (#16 の CLI 版。正本は触らない提示層の掃除)。
                println!("\n{}", narration.replace("\\n", "\n"));
                // 発火ビートを先に解決 (表示と GM への還流の素)。ビートは GM が見ていない
                // 筋書きの出来事なので、経緯ログと継続文脈の両方へ併記する。
                let beats = resolve_recall(&lore, &fired);
                let beat_texts: Vec<String> = beats.iter().map(|b| b.narration.clone()).collect();
                // spec 41: プレイヤーに見せた場面 (memoria の mode: scene) は「見せた」側の経路へ
                // (継続文脈 + 経緯ログ)。GM にだけ渡す背景 (hint) は下で pending_lore に積む。
                let scene_texts = harness::scene_texts(&beats);
                // 経緯ログに積む (GM の summary、無ければ narration 冒頭へ fallback。
                // tags/checks は engine 事実の機械タグ = retrieval の接地、spec 08-B)。
                history.push(harness::chronicle_entry(
                    state.turn,
                    &action_text,
                    &summary,
                    &narration,
                    &beat_texts,
                    &scene_texts,
                    &tags,
                    &checks,
                ));
                // 次ターンの継続文脈に持ち越す (ビート込み)。
                harness::push_recent_narration(
                    &mut recent_narrations,
                    // spec 35: GM への還流は id つきの書式 (段の形で思い出させる)。
                    harness::carryover_narration(&gm_narration, &beat_texts, &scene_texts, &checks),
                    recent_limit,
                );
                last_display = harness::carryover_narration(&narration, &beat_texts, &scene_texts, &checks);
                for r in &rolls {
                    let mark = if r.success { "成功" } else { "失敗" };
                    println!("  🎲 1d{} = {} (DC {}) → {mark}", r.sides, r.result, r.dc);
                }
                // 技能判定の結果。percentile (degree あり) はロールアンダー書式 (spec 16)。
                for c in &checks {
                    if let Some(degree) = &c.degree {
                        let rel = if c.success { "≤" } else { ">" };
                        println!(
                            "  🎯 {} {} 判定: d100={} {rel} 目標値{} → {}",
                            c.entity,
                            c.stat,
                            c.roll,
                            c.dc,
                            harness::prompt::degree_label_ja(degree)
                        );
                        continue;
                    }
                    let mark = if c.success { "成功" } else { "失敗" };
                    let dice = if c.count > 1 || c.times > 1 {
                        let mult = if c.times > 1 { format!("×{}", c.times) } else { String::new() };
                        format!("{}d{}(合計{}){}", c.count, c.sides, c.roll, mult)
                    } else {
                        format!("1d{}({})", c.sides, c.roll)
                    };
                    println!(
                        "  🎯 {} {} 判定: {dice}{:+} = {} (DC {}) → {mark}",
                        c.entity, c.stat, c.modifier, c.total, c.dc
                    );
                }
                // 可変量ダイス (spec 16): 「SAN -4 (1d6=4)」— 出目まで監査可能に表示。
                for sr in &stat_rolls {
                    let dice: Vec<String> = sr.rolls.iter().map(|r| r.to_string()).collect();
                    let bonus = if sr.bonus != 0 { format!("{:+}", sr.bonus) } else { String::new() };
                    println!(
                        "  🎲 {} {} {:+} ({}d{}{}={})",
                        sr.entity,
                        sr.key,
                        sr.amount,
                        sr.count,
                        sr.sides,
                        bonus,
                        dice.join("+")
                    );
                }
                pending_checks = checks; // 次ターンへ持ち越し
                // spec 18 Phase C: 対決 (contest) は CLI では自動でラウンドを回し切る
                // (⚔ クリックは GUI の演出。台本流し込みと衝突させない)。決着 digest を
                // 継続文脈と経緯ログへ併記して GM に還流する。
                while state.pending_contest.is_some() {
                    match gm_core::contest_round(&mut state, &scenario) {
                        Ok(r) => {
                            let line = |c: &gm_core::CheckOutcome| -> String {
                                if let Some(deg) = &c.degree {
                                    format!(
                                        "{} d100={} ≤{} [{}]",
                                        c.entity,
                                        c.roll,
                                        c.dc,
                                        harness::prompt::degree_label_ja(deg)
                                    )
                                } else {
                                    format!("{} {}d{}({}){:+}={}", c.entity, c.count, c.sides, c.roll, c.modifier, c.total)
                                }
                            };
                            let mark = match r.outcome.as_str() {
                                "win" => "勝ち",
                                "lose" => "負け",
                                _ => "引き分け",
                            };
                            println!("  ⚔ {} vs {} → {mark}", line(&r.player), line(&r.opponent));
                            if !r.narration.is_empty() {
                                println!("    {}", r.narration);
                            }
                            let fired_beats = resolve_recall(&lore, &r.fired);
                            for beat in &fired_beats {
                                for l in beat_lines(beat) {
                                    println!("{l}");
                                }
                            }
                            carry_fired_lore(
                                &fired_beats,
                                &mut pending_lore,
                                &mut recent_narrations,
                                &mut last_display,
                                &mut history,
                            );
                            if let Some(end) = r.ended {
                                let digest = harness::contest_digest(&end);
                                println!("  [{digest}]");
                                harness::extend_last_narration(&mut recent_narrations, std::slice::from_ref(&digest), &[], &[]);
                                let mut shown = vec![std::mem::take(&mut last_display)];
                                harness::extend_last_narration(&mut shown, std::slice::from_ref(&digest), &[], &[]);
                                last_display = shown.pop().unwrap_or_default();
                                if let Some(h) = history.last_mut() {
                                    h.summary.push_str(&format!("／{digest}"));
                                }
                            }
                        }
                        Err(_) => break, // 防御 (定義消失等) — 帳簿は engine 側で破棄済み
                    }
                }
                // spec 18 Phase B: 決断つき判定 (プッシュ/差分買い) の決断 UI は GUI の責務 —
                // CLI (作者テスト用) は**自動 Accept** で失敗帰結を確定して進む (対話プロンプトは
                // 台本流し込みと衝突するため足さない)。最終 check を還流用に差し替える。
                while !state.pending_decisions.is_empty() {
                    match gm_core::resolve_decision(&mut state, &scenario, gm_core::DecisionChoice::Accept) {
                        Ok(r) => {
                            println!(
                                "  [決断つき判定 → CLI は自動で失敗を受け入れた (プッシュ/買いは GUI で)]"
                            );
                            if !r.check.narration.is_empty() {
                                println!("  {}", r.check.narration);
                            }
                            let fired_beats = resolve_recall(&lore, &r.fired);
                            for beat in &fired_beats {
                                for l in beat_lines(beat) {
                                    println!("{l}");
                                }
                            }
                            carry_fired_lore(
                                &fired_beats,
                                &mut pending_lore,
                                &mut recent_narrations,
                                &mut last_display,
                                &mut history,
                            );
                            // 凍結行を最終結果で差し替え (pending は還流されないため)。
                            if let Some(slot) = pending_checks.iter_mut().find(|c| c.pending) {
                                *slot = r.check;
                            }
                        }
                        Err(_) => break, // 防御 (UnknownChallenge 等) — 凍結は engine 側で破棄済み
                    }
                }
                // 反応ビート (Phase C) + memoria_bridge: 発火点で伏線を recall して語りに注入。
                for beat in beats {
                    for l in beat_lines(&beat) {
                        println!("{l}");
                    }
                    for frag in &beat.recalled {
                        // GM にだけ渡す背景 (hint) を次ターンの語りに織り込ませるため持ち越す。
                        // 場面 (scene) は表示済みで、上の継続文脈と経緯ログに入れてある (spec 41)。
                        if frag.mode == harness::LoreMode::Hint {
                            pending_lore.push(frag.clone());
                        }
                    }
                }
                // 核心的未知の計測: 何回の再生成で合法な ops に収束したか + なぜ却下されたか。
                if attempts > 1 {
                    println!("  [GM は {attempts} 回目の提案で筋を通した]");
                    // やり直しの原因は二種 (却下 / 出力が壊れて読めなかった)。区別して出す。
                    for (i, cause) in retries.iter().enumerate() {
                        match cause {
                            harness::RetryCause::Rejected(reasons) => {
                                let why: Vec<String> =
                                    reasons.iter().map(|r| r.localize(lang)).collect();
                                println!("    ✗ {} 回目却下: {}", i + 1, why.join(" / "));
                            }
                            harness::RetryCause::Malformed { detail } => {
                                println!("    ✗ {} 回目は出力が壊れて読めなかった: {detail}", i + 1);
                            }
                        }
                    }
                }
                // spec 35 の逃げ道 (LLM_LENIENT_SPEAKERS): 引けない話者名の段を却下せず地の文へ降ろした。
                for r in &demoted {
                    println!("  [話者を引けず地の文にした: {}]", r.localize(lang));
                }
                println!(
                    "  [所在: {} / 所持: {} / 能力値: {}]",
                    state.location,
                    inventory(&state),
                    stats_line(&state, &scenario),
                );

                // goal 到達処理: キャンペーンなら発火 GoalId で次モジュールへ遷移、単発なら終了。
                if let Some(reached) = scenario.reached(&state) {
                    match &campaign {
                        Some(camp) => {
                            let from = current_module.as_deref().unwrap_or("");
                            match harness::advance_campaign_with(
                                camp,
                                &root,
                                campaign_manifest.as_ref(),
                                &mut campaign_memory,
                                from,
                                &scenario,
                                &state,
                            )? {
                                // 辺が在る = 次モジュールへ。状態を持ち越し骨格だけ差し替える。
                                Some(adv) => {
                                    // spec 10: 章の締めであらすじ圧縮 (章替わりマーカーを刻む前 =
                                    // 新章の行を範囲に混ぜない。章題は遷移元モジュールの title)。
                                    if let Some(job) = synopsis.on_transition(&history, &scenario.title)
                                    {
                                        println!("  （あらすじをまとめています…）");
                                        run_synopsis_job(
                                            summary_client.as_ref(),
                                            &client,
                                            &mut synopsis,
                                            &history,
                                            &job,
                                            harness::prompt::narration_language(&scenario, lang),
                                        )
                                        .await;
                                    }
                                    println!(
                                        "\n━━ エンディング『{reached}』→ 次モジュール『{}』へ ━━",
                                        adv.scenario.title
                                    );
                                    current_module = Some(adv.module_id);
                                    scenario = adv.scenario;
                                    state = adv.state;
                                    // 判定様式は遷移先モジュールに従う (spec 16)。
                                    client.set_excluded_ops(harness::excluded_check_ops(&scenario));
                                    pending_lore = Vec::new();
                                    pending_checks = Vec::new();
                                    recent_narrations.clear(); // 新モジュール=新しい情景
                                    // 経緯は捨てない (跨いで覚えるのが chronicle の眼目)。章替わりを刻む。
                                    history.push(harness::TurnLog {
                                        turn: state.turn,
                                        player: "（章の移り変わり）".into(),
                                        summary: format!("『{}』へ移った", scenario.title),
                                        ..Default::default()
                                    });
                                    println!("=== {} ===", scenario.title);
                                    if let Some(loc) = scenario.location(&state.location) {
                                        println!("{}\n", loc.description);
                                    }
                                    continue;
                                }
                                // 辺が無い = 終端エンディング。バナー → エピローグで幕 (spec 11)。
                                None => {
                                    println!(
                                        "\n🎉 キャンペーン完了。エンディング『{reached}』(turn {}).",
                                        state.turn
                                    );
                                    print_epilogue(
                                        &client, &scenario, &state, &synopsis, &history,
                                        last_display.as_str(), lang,
                                    )
                                    .await;
                                    break;
                                }
                            }
                        }
                        None => {
                            // 単発シナリオのクリア。バナー → エピローグで幕 (spec 11)。
                            println!("\n🎉 クリア。goal 到達 (turn {}).", state.turn);
                            print_epilogue(
                                &client, &scenario, &state, &synopsis, &history,
                                last_display.as_str(), lang,
                            )
                            .await;
                            break;
                        }
                    }
                }

                // spec 10: あふれ契機 (+ 遷移凍結のリトライ) の圧縮。1 ターン高々 1 ジョブ。
                // 遷移ターンは上の分岐で continue/break 済みなのでここには来ない。
                if let Some(job) = synopsis.next_job(&history) {
                    println!("  （あらすじをまとめています…）");
                    let language = harness::prompt::narration_language(&scenario, lang);
                    run_synopsis_job(summary_client.as_ref(), &client, &mut synopsis, &history, &job, language)
                        .await;
                }
            }
            Ok(TurnOutcome::Rejected { last_reasons, attempts }) => {
                println!("\n（GM は {attempts} 回試みたが、筋の通る一手を出せなかった）");
                for r in &last_reasons {
                    println!("  - {}", r.localize(lang));
                }
                println!("  ※ 状態は変化していません。別の行動を試してください。");
            }
            Err(e) => {
                eprintln!("\n[エラー] {e}");
                eprintln!("→ ネットワーク / API キー / モデルの tool-use 対応を確認してください。");
            }
        }
    }

    println!("\nセッション終了 (turn {}).", state.turn);
    Ok(())
}

/// 発火ビート 1 件の表示行 (spec 41)。`✦` = ビート本文、`│` = プレイヤーに見せる場面
/// (memoria の `mode: scene`)、`┊` = GM にだけ渡す背景 (`mode: hint`。作者の確認用に CLI では見せる —
/// アプリは ◈ に畳む)。`measure/spec35_phase_e/report.py` がこの行頭の印で読み分ける。
fn beat_lines(beat: &harness::FiredBeat) -> Vec<String> {
    let mut lines = vec![format!("  ✦ {}", beat.narration)];
    for frag in &beat.recalled {
        let mark = match frag.mode {
            harness::LoreMode::Scene => "    │ ",
            harness::LoreMode::Hint => "    ┊ ",
        };
        lines.push(format!("{mark}{}", frag.text.trim().replace('\n', &format!("\n{mark}"))));
    }
    lines
}

/// 判定の帰結 (対決の 1 交換・決断) から連鎖した発火の伏線を、ターン本体の発火と同じ経路へ回す
/// (spec 41。アプリの `commands/dice.rs` と同じ)。hint は次のターンの `pending_lore` へ、scene は
/// 直前の語り (GM への継続文脈と表示) と経緯ログの最後の行へ継ぎ足す。
fn carry_fired_lore(
    beats: &[harness::FiredBeat],
    pending_lore: &mut Vec<harness::MemoryFragment>,
    recent_narrations: &mut Vec<String>,
    last_display: &mut String,
    history: &mut [harness::TurnLog],
) {
    pending_lore.extend(harness::hint_fragments(beats));
    let scenes = harness::scene_texts(beats);
    if scenes.is_empty() {
        return;
    }
    harness::extend_last_narration(recent_narrations, &[], &scenes, &[]);
    let mut shown = vec![std::mem::take(last_display)];
    harness::extend_last_narration(&mut shown, &[], &scenes, &[]);
    *last_display = shown.pop().unwrap_or_default();
    if let Some(h) = history.last_mut() {
        h.summary.push_str(&harness::scene_summary(&scenes));
    }
}

fn inventory(state: &GameState) -> String {
    if state.inventory.values().all(|s| s.is_empty()) {
        "なし".to_string()
    } else {
        state
            .inventory
            .iter()
            .filter(|(_, s)| !s.is_empty())
            .map(|(eid, s)| format!("{eid}: {}", s.iter().cloned().collect::<Vec<_>>().join(", ")))
            .collect::<Vec<_>>()
            .join(" / ")
    }
}

fn stats_line(state: &GameState, scenario: &Scenario) -> String {
    if state.entities.is_empty() {
        "なし".to_string()
    } else {
        state
            .entities
            .iter()
            .map(|(eid, stats)| {
                // プレイヤー向け表示なので hidden_stats (GM は見る秘密) も internal_stats
                // (engine 帳簿) も両方隠す。
                let kv = stats
                    .iter()
                    .filter(|(k, _)| {
                        !scenario.hidden_stats.contains(*k) && !scenario.internal_stats.contains(*k)
                    })
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{eid}({kv})")
            })
            .filter(|line| !line.ends_with("()"))
            .collect::<Vec<_>>()
            .join(" / ")
    }
}


#[cfg(test)]
mod carryover_tests {
    use super::beat_lines;

    /// spec 41: CLI の表示で、見せる場面 (scene) と GM にだけ渡す背景 (hint) の行頭の印を分ける
    /// (report.py と読み物がこの印で読み分ける。E-2 は両方が `┊` で、背景まで二度出しに見えた)。
    #[test]
    fn beat_lines_mark_scene_and_hint_apart() {
        let frag = |text: &str, mode| harness::MemoryFragment { id: "x".into(), tags: vec![], text: text.into(), mode };
        let beat = harness::FiredBeat {
            id: "t".into(),
            narration: "るか「…」".into(),
            recalled: vec![
                frag("——昔から、そうだった。\n今日、ありがと", harness::LoreMode::Scene),
                frag("背景の一節", harness::LoreMode::Hint),
            ],
            image: None,
            image_mode: None,
            image_hold: None,
            sound: None,
        };
        assert_eq!(
            beat_lines(&beat),
            vec![
                "  ✦ るか「…」".to_string(),
                "    │ ——昔から、そうだった。\n    │ 今日、ありがと".to_string(),
                "    ┊ 背景の一節".to_string(),
            ]
        );
    }

    /// 【一度きりの持ち越しは受理されたときだけ入れ替える (2026-11-24)】アプリの
    /// `one_turn_carryovers_survive_a_rejected_turn` の CLI 版。想起した伏線と直前の判定の結果を
    /// run_turn の直後 (結果を見る前) に空にしていたので、却下か LLM の失敗で終わったターンで
    /// 失われていた。ループは本物の LLM を要するので、ここは形の表明。
    #[test]
    fn one_turn_carryovers_are_replaced_only_on_accept() {
        let src = include_str!("main.rs");
        let call = src.find("let outcome = run_turn(").expect("run_turn の呼び出し");
        let arms = call + src[call..].find("match outcome {").expect("結果の match");
        let accepted = arms + src[arms..].find("Ok(TurnOutcome::Accepted {").expect("受理の腕");
        let rejected = accepted + src[accepted..].find("Ok(TurnOutcome::Rejected {").expect("却下の腕");
        let before_match = &src[call..arms];
        let accepted_arm = &src[accepted..rejected];
        for name in ["pending_lore", "pending_checks"] {
            assert!(
                !before_match.contains(&format!("{name} = ")),
                "{name} を結果を見る前に空にすると、却下されたターンで失われる"
            );
        }
        // 受理の腕には章の移り変わりでも空にする行があるので、「このターンの発火を積む前に空にする」
        // まで見る (後ろの行に当たって緑になるのを防ぐ)。
        let clear = accepted_arm.find("pending_lore = Vec::new()").expect("受理されたら伏線は入れ替える");
        let push = accepted_arm.find("pending_lore.push(").expect("このターンの発火を積む");
        assert!(clear < push, "伏線はこのターンの発火を積む前に空にする (空にしないと前の伏線が積み残る)");
        assert!(accepted_arm.contains("pending_checks = checks"), "受理されたら判定の結果を入れ替える");
    }
}
