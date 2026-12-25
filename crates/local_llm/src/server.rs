//! ローカルのモデルのサーバー (spec 43 D6)。[`LocalModelHost`] を実装する。
//!
//! - **サーバーは同時に 1 つ**。最初の呼び出しで起こす。別のモデル・別のコンテキスト長・GPU の設定の変更は、
//!   **答えている途中の要求が終わるのを待って**止めてから起こし直す（[`LocalEndpoint`] の lease がその印）
//! - **人が止めるとき（[`LocalServers::stop`]）とアプリの終了（[`LocalServers::stop_all`]）は待たない**。起こしている
//!   途中でも切り上げる。Windows ではジョブオブジェクトで、アプリが落ちても木ごと止まる（`command-group` の
//!   `kill_on_drop`）。Unix にはこの仕組みが無く、落ちたときはサーバーが残りうる
//! - **子プロセスの環境は閉じる**（`llama-server` は 167 個の環境変数を引数として読み、`LLAMA_ARG_TOOLS` は
//!   シェル実行を含む組み込みツールを有効にする）。渡すのは Windows の `SystemRoot` / `windir` / `TEMP` / `TMP`
//!   （無いと Winsock が bind に失敗する）と鍵の `LLAMA_API_KEY` だけ
//! - **引数は閉じた並び**。`--offline` と `--cors-origins localhost` を必ず付ける
//! - **鍵は起こすたびの乱数**。メモリにだけ置き、ディスク・コマンド行・ログに出さない
//! - **ポートは起こす直前に選んで渡し**、bind に失敗して終わったときだけ選び直す（3 回まで）
//! - **GPU は llama.cpp に任せる**。設定で切ったときだけ `--device none`。GPU で準備の前に終わったら
//!   CPU で 1 回だけ起こし直し、動いたらそのモデルはアプリの終了か設定の切り替えまで GPU を試さない
//! - 標準出力と標準エラーは `server.log` へ。起動できなかった理由はその末尾から読む

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use command_group::{AsyncCommandGroup, AsyncGroupChild};
use llm_client::local::{
    EndpointFuture, LocalEndpoint, LocalModelHost, LocalModelReason, LocalModelRef, LocalModelUnavailable, LocalTarget,
};
use serde::Serialize;

use super::settings::LocalLlmSettings;
use super::{runtime, LocalLlmPaths};

/// 起動の待ちの上限。実測は 1〜15 秒で、最初の読み込みと遅いディスクを見込んだ値。
pub const READY_TIMEOUT: Duration = Duration::from_secs(120);

/// bind に失敗したときに選び直す回数。
const BIND_ATTEMPTS: usize = 3;

/// `server.log` の上限（8 MB）。
const MAX_SERVER_LOG_BYTES: u64 = 8 * 1024 * 1024;

/// 子へ渡す環境変数（Windows）。鍵は別に足す。
#[cfg(windows)]
const BASE_ENV: &[&str] = &["SystemRoot", "windir", "TEMP", "TMP"];
/// 子へ渡す環境変数（Unix）。実測で `env -i` でも起動した。
#[cfg(not(windows))]
const BASE_ENV: &[&str] = &[];

/// 鍵の環境変数名（`llama-server --help` の `(env: LLAMA_API_KEY)`。実測）。
const KEY_ENV: &str = "LLAMA_API_KEY";

/// 何を起こすか。本番は `program = None`（固定した版の `llama-server`）。
#[derive(Debug, Clone)]
pub struct ServerOptions {
    /// 結合テストの偽のサーバー（実行ファイルと、その前に置く引数）。**本番の組み立てはこの値を作らない。**
    pub program: Option<(PathBuf, Vec<OsString>)>,
    /// 起動の待ちの上限。
    pub ready_timeout: Duration,
}

impl Default for ServerOptions {
    fn default() -> Self {
        Self {
            program: None,
            ready_timeout: READY_TIMEOUT,
        }
    }
}

struct Running {
    model: LocalModelRef,
    child: AsyncGroupChild,
    /// 起こすたびの鍵。
    key: String,
    /// 答えている途中の要求が読みの錠を持つ。書きの錠が取れたら、誰も使っていない。
    gate: Arc<tokio::sync::RwLock<()>>,
    context_length: u32,
    port: u16,
    /// `--device none` で起こしたか。
    cpu_only: bool,
    placement: Placement,
}

/// モデルをどこで動かしているか（**表示にだけ使う** — この値で動作を変えない）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "device", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum Placement {
    /// GPU。`layers < total` なら載りきっておらず、残りの層を CPU が受け持つ（出力が大きく遅くなる）。
    /// コンテキスト長が大きすぎると、`layers` が 0 か 1 で記憶もまるごと CPU にある形になる。
    Gpu {
        /// GPU に載った層。
        layers: u32,
        /// 全部の層。
        total: u32,
    },
    /// CPU だけ。
    Cpu {
        /// GPU で起こせなかったので CPU で起こし直した。
        fell_back: bool,
    },
    /// ログから読めなかった。
    Unknown,
}

impl Placement {
    /// 計器の `gpu_layers=`。装置の名前は書かない。
    fn label(self) -> String {
        match self {
            Self::Gpu { layers, total } => format!("{layers}/{total}"),
            Self::Cpu { .. } => "cpu".to_owned(),
            Self::Unknown => "-".to_owned(),
        }
    }
}

/// 動いているサーバーの今の姿。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningView {
    pub model: LocalModelRef,
    pub placement: Placement,
    pub context_length: u32,
}

/// 起動の失敗（報告用。**ファイルのパスと鍵を含めない**）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartFailureView {
    pub model: LocalModelRef,
    pub reason: LocalModelReason,
    pub detail: String,
    pub context_length: u32,
}

/// GPU を使うかの、いまの状態。
struct GpuState {
    settings: LocalLlmSettings,
    /// `settings.json` が読めなかった理由（読めなければ既定で動き、書き戻さない）。
    error: Option<String>,
    /// GPU で起こせなかったモデル（アプリの終了か設定の切り替えまで）。
    failed: HashSet<LocalModelRef>,
}

/// 推論サーバーの持ち主。
pub struct LocalServers {
    paths: LocalLlmPaths,
    opts: ServerOptions,
    /// 起こすのも止めるのもこの 1 本で直列にする。**起こしている間は持ち続け、答え終わるのを待つ間は持たない。**
    slot: tokio::sync::Mutex<Option<Running>>,
    /// 人が止めた・終了した回数。起こしている途中で変わったら切り上げる。
    stops: AtomicU64,
    /// アプリの終了が始まった。以後は起こさない。
    closed: AtomicBool,
    last_failure: std::sync::Mutex<Option<StartFailureView>>,
    /// 最後に起こしたとき（落ちた回も含む）に llama.cpp が見つけた GPU の名前。表示と報告だけに使う。
    gpu_name: std::sync::Mutex<Option<String>>,
    gpu: std::sync::Mutex<GpuState>,
}

/// 起こせなかった理由（内側）。bind の失敗は選び直し、準備の前に終わった形は CPU で起こし直す。
enum StartFailure {
    Bind,
    Crashed(LocalModelUnavailable),
    Unavailable(LocalModelUnavailable),
}

impl LocalServers {
    /// 置き場と起こし方から作る。まだ何も起こさない。
    pub fn new(paths: LocalLlmPaths, opts: ServerOptions) -> Self {
        let (settings, error) = match LocalLlmSettings::load(&paths) {
            Ok(settings) => (settings, None),
            Err(why) => (LocalLlmSettings::default(), Some(why)),
        };
        Self {
            paths,
            opts,
            slot: tokio::sync::Mutex::new(None),
            stops: AtomicU64::new(0),
            closed: AtomicBool::new(false),
            last_failure: std::sync::Mutex::new(None),
            gpu_name: std::sync::Mutex::new(None),
            gpu: std::sync::Mutex::new(GpuState { settings, error, failed: HashSet::new() }),
        }
    }

    fn gpu(&self) -> std::sync::MutexGuard<'_, GpuState> {
        self.gpu.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// GPU を使う設定か。
    pub fn use_gpu(&self) -> bool {
        self.gpu().settings.use_gpu
    }

    /// `settings.json` が読めなかった理由。
    pub fn settings_error(&self) -> Option<String> {
        self.gpu().error.clone()
    }

    /// GPU を使うかを変えて保存する。**動いているサーバーは止めない** — 次の呼び出しで起こし直す（答えている途中の
    /// 要求を切らない）。GPU で起こせなかった印もここで消える（もう一度試す唯一の操作）。
    ///
    /// # Errors
    /// 設定が読めなかった（書き戻さない）・書けない場合（理由の文）。
    pub fn set_use_gpu(&self, use_gpu: bool) -> Result<(), String> {
        let mut gpu = self.gpu();
        if let Some(why) = &gpu.error {
            return Err(why.clone());
        }
        let settings = LocalLlmSettings { use_gpu };
        settings.save(&self.paths).map_err(|err| err.to_string())?;
        gpu.settings = settings;
        gpu.failed.clear();
        Ok(())
    }

    /// このモデルを `--device none` で起こすか。
    fn wants_cpu(&self, model: &LocalModelRef) -> bool {
        let gpu = self.gpu();
        !gpu.settings.use_gpu || gpu.failed.contains(model)
    }

    /// ほかの版の配布物を消す。**サーバーが 1 つでも動いていれば何もしない** — 錠を持ったまま見て消すので、
    /// 消している間に起きることも無い。
    pub async fn sweep_runtimes(&self, asset: &runtime::RuntimeAsset) {
        let slot = self.slot.lock().await;
        if slot.is_none() {
            runtime::sweep_old(&self.paths, asset);
        }
    }

    /// 置き場。
    pub fn paths(&self) -> &LocalLlmPaths {
        &self.paths
    }

    /// 直近の起動の失敗。
    pub fn last_failure(&self) -> Option<StartFailureView> {
        self.last_failure.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// 最後に見つけた GPU の名前。
    pub fn gpu_name(&self) -> Option<String> {
        self.gpu_name.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn remember_gpu(&self, log: &str) {
        if let Some(name) = parse_gpu_name(log) {
            *self.gpu_name.lock().unwrap_or_else(PoisonError::into_inner) = Some(name);
        }
    }

    /// いま動いているもの（待たない）。**起こしている間（最大 120 秒）は錠が塞がるので、そのときは `None`** —
    /// 画面の一覧がサーバーの起動を待って固まらないようにする。
    pub fn running_now(&self) -> Option<RunningView> {
        let mut slot = self.slot.try_lock().ok()?;
        let running = slot.as_mut()?;
        matches!(running.child.try_wait(), Ok(None)).then(|| RunningView {
            model: running.model.clone(),
            placement: running.placement,
            context_length: running.context_length,
        })
    }

    /// そのモデルのサーバーを**今すぐ**止める（人が押した）。答えている途中の要求は失敗する。
    /// 起こしている途中なら切り上げる。
    pub async fn stop(&self, model: &LocalModelRef) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        let mut slot = self.slot.lock().await;
        if let Some(running) = slot.take_if(|r| r.model == *model) {
            shut(running).await;
        }
    }

    /// 使っているモデルでなければ止める（割り当てが変わった）。**答え終わるのを待つ。**
    pub async fn retain(&self, in_use: &HashSet<LocalModelRef>) {
        let gate = match &*self.slot.lock().await {
            Some(r) if !in_use.contains(&r.model) => Arc::clone(&r.gate),
            _ => return,
        };
        self.shut_when_idle(gate).await;
    }

    /// 全部止め、以後は起こさない（アプリの終了）。答えている途中の要求も起こしている途中も待たない。
    pub async fn stop_all(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.stops.fetch_add(1, Ordering::SeqCst);
        if let Some(running) = self.slot.lock().await.take() {
            shut(running).await;
        }
    }

    /// その印のサーバーを、使っている要求が無くなってから止める。待つ間 `slot` の錠は持たない
    /// （持つと、人の「止める」とアプリの終了が、答えの終わりまで待たされる）。
    async fn shut_when_idle(&self, gate: Arc<tokio::sync::RwLock<()>>) {
        let _idle = gate.write().await;
        let mut slot = self.slot.lock().await;
        if let Some(running) = slot.take_if(|r| Arc::ptr_eq(&r.gate, &gate)) {
            shut(running).await;
        }
    }

    async fn acquire(&self, target: &LocalTarget) -> Result<LocalEndpoint, LocalModelUnavailable> {
        let LocalTarget { model, context_length } = target;
        loop {
            let mut slot = self.slot.lock().await;
            if self.closed.load(Ordering::SeqCst) {
                return Err(LocalModelUnavailable::new(LocalModelReason::NotRunning, "アプリを終了しています"));
            }
            let cpu_only = self.wants_cpu(model);
            if let Some(running) = slot.as_mut() {
                if !matches!(running.child.try_wait(), Ok(None)) {
                    // 落ちていた。この呼び出しで 1 回だけ起こし直す。
                    note!("server: model={} event=crash port={} ms=0", running.model.label(), running.port);
                    *slot = None;
                } else if running.model == *model
                    && running.context_length == *context_length
                    && running.cpu_only == cpu_only
                {
                    let gate = Arc::clone(&running.gate);
                    match Arc::clone(&gate).try_read_owned() {
                        Ok(lease) => return Ok(running.endpoint(lease)),
                        Err(_) => {
                            // 止める側が待っている。錠を放して先に通し、見直す。
                            drop(slot);
                            drop(gate.read().await);
                            continue;
                        }
                    }
                } else {
                    // 別のモデル・別のコンテキスト長・GPU の設定が変わった（どれも起動時にしか決められない）。
                    let gate = Arc::clone(&running.gate);
                    drop(slot);
                    self.shut_when_idle(gate).await;
                    continue;
                }
            }
            let stops = self.stops.load(Ordering::SeqCst);
            let started = self.start(model, *context_length, stops).await;
            *self.last_failure.lock().unwrap_or_else(PoisonError::into_inner) =
                // 人が止めたのは失敗ではない。
                started.as_ref().err().filter(|err| err.reason != LocalModelReason::NotRunning).map(|err| StartFailureView {
                    model: model.clone(),
                    reason: err.reason,
                    detail: err.detail.clone(),
                    context_length: *context_length,
                });
            let running = slot.insert(started?);
            let lease = Arc::clone(&running.gate)
                .try_read_owned()
                .map_err(|err| LocalModelUnavailable::new(LocalModelReason::StartFailed, err.to_string()))?;
            return Ok(running.endpoint(lease));
        }
    }

    fn program(&self) -> Result<(PathBuf, Vec<OsString>), LocalModelUnavailable> {
        if let Some(program) = &self.opts.program {
            return Ok(program.clone());
        }
        let Some(asset) = runtime::current() else {
            return Err(LocalModelUnavailable::new(
                LocalModelReason::MissingRuntime,
                "この OS / アーキテクチャ向けの推論サーバーはありません",
            ));
        };
        let exe = runtime::server_exe(&self.paths, &asset);
        if !exe.is_file() {
            return Err(LocalModelUnavailable::new(
                LocalModelReason::MissingRuntime,
                format!("推論サーバー（llama.cpp {}）をまだ取得していません", asset.version),
            ));
        }
        Ok((exe, Vec::new()))
    }

    async fn start(
        &self,
        model: &LocalModelRef,
        context_length: u32,
        stops: u64,
    ) -> Result<Running, LocalModelUnavailable> {
        let (program, prefix) = self.program()?;
        let model_path = self
            .paths
            .model_file(model)
            .map_err(|why| LocalModelUnavailable::new(LocalModelReason::MissingModel, why))?;
        if !model_path.is_file() {
            return Err(LocalModelUnavailable::new(
                LocalModelReason::MissingModel,
                "この端末にモデルのファイルがありません",
            ));
        }
        let cpu_only = self.wants_cpu(model);
        let launch = Launch { program: &program, prefix: &prefix, model_path: &model_path, context_length, stops };
        match self.start_on(model, &launch, cpu_only).await {
            Err(StartFailure::Crashed(_)) if !cpu_only => {}
            other => {
                let mut running = other.map_err(StartFailure::into_unavailable)?;
                // 前に GPU で落ちたモデルは、起こし直した 2 回目以降もその印を出し続ける。
                let gpu = self.gpu();
                if cpu_only && gpu.settings.use_gpu && gpu.failed.contains(model) {
                    running.placement = Placement::Cpu { fell_back: true };
                }
                return Ok(running);
            }
        }
        // GPU で準備の前に終わった（ドライバーとの相性・メモリの不足）。CPU で 1 回だけ起こし直す。
        note!("server: model={} event=gpu_fallback", model.label());
        let mut running = self
            .start_on(model, &launch, true)
            .await
            .map_err(StartFailure::into_unavailable)?;
        // CPU では動いた = 落ちた理由は GPU の側。印を付けるのはここだけ（モデルのファイルが壊れていれば CPU でも落ちる）。
        self.gpu().failed.insert(model.clone());
        running.placement = Placement::Cpu { fell_back: true };
        Ok(running)
    }

    /// 決めた装置で起こす。bind の失敗だけはポートを選び直す。
    async fn start_on(
        &self,
        model: &LocalModelRef,
        launch: &Launch<'_>,
        cpu_only: bool,
    ) -> Result<Running, StartFailure> {
        for attempt in 1..=BIND_ATTEMPTS {
            match self.start_once(model, launch, cpu_only).await {
                Err(StartFailure::Bind) => {
                    note!(
                        "server: model={} event=bind_retry attempt={attempt}",
                        model.label()
                    );
                }
                other => return other,
            }
        }
        Err(unavailable(
            LocalModelReason::StartFailed,
            format!("ポートの確保に {BIND_ATTEMPTS} 回失敗しました"),
        ))
    }

    async fn start_once(
        &self,
        model: &LocalModelRef,
        launch: &Launch<'_>,
        cpu_only: bool,
    ) -> Result<Running, StartFailure> {
        let &Launch { program, prefix, model_path, context_length, stops } = launch;
        let port = free_port().map_err(|err| unavailable(LocalModelReason::StartFailed, err))?;
        let key = new_key();
        let log_path = self.paths.server_log();
        if let Some(dir) = log_path.parent() {
            std::fs::create_dir_all(dir).map_err(|err| unavailable(LocalModelReason::StartFailed, err))?;
        }
        let log = open_server_log(&log_path)
            .map_err(|err| unavailable(LocalModelReason::StartFailed, err))?;
        let log_start = log.metadata().map(|m| m.len()).unwrap_or(0);
        let log_err = log
            .try_clone()
            .map_err(|err| unavailable(LocalModelReason::StartFailed, err))?;

        let mut cmd = tokio::process::Command::new(program);
        cmd.args(prefix);
        cmd.args(server_args(model_path, port, context_length, cpu_only));
        cmd.env_clear();
        for name in BASE_ENV {
            if let Some(value) = std::env::var_os(name) {
                cmd.env(name, value);
            }
        }
        cmd.env(KEY_ENV, &key);
        if let Some(dir) = program.parent() {
            cmd.current_dir(dir);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(log_err));
        let mut group = cmd.group();
        group.kill_on_drop(true);
        #[cfg(windows)]
        {
            // GUI から起こすとコンソールの窓が出る。
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            group.creation_flags(CREATE_NO_WINDOW);
        }
        let started = Instant::now();
        let mut child = group
            .spawn()
            .map_err(|err| unavailable(LocalModelReason::StartFailed, err))?;
        note!(
            "server: model={} event=start port={port} ms=0",
            model.label()
        );

        let health = health_client();
        let root = format!("http://127.0.0.1:{port}");
        loop {
            if self.stops.load(Ordering::SeqCst) != stops {
                let _ = child.kill().await;
                let _ = child.wait().await;
                return Err(unavailable(LocalModelReason::NotRunning, "起動の途中で止めました"));
            }
            if let Ok(Some(_)) = child.try_wait() {
                self.remember_gpu(&read_start_log(&log_path, log_start));
                // 理由の文は画面と報告に出る。置き場のパス（利用者の名前が入りうる）は落とす。
                let tail = read_log_tail(&log_path, log_start)
                    .replace(&*self.paths.root().to_string_lossy(), "<local_llm>");
                let failure = classify_exit(&tail);
                note!(
                    "server: model={} event=crash port={port} ms={}",
                    model.label(),
                    started.elapsed().as_millis()
                );
                return Err(failure);
            }
            if is_our_server(&health, &root, &key).await {
                let start_log = read_start_log(&log_path, log_start);
                self.remember_gpu(&start_log);
                let placement = parse_placement(&start_log);
                note!(
                    "server: model={} event=ready port={port} ms={} gpu_layers={}",
                    model.label(),
                    started.elapsed().as_millis(),
                    placement.label()
                );
                return Ok(Running {
                    model: model.clone(),
                    child,
                    key,
                    gate: Arc::new(tokio::sync::RwLock::new(())),
                    context_length,
                    port,
                    cpu_only,
                    placement,
                });
            }
            if started.elapsed() >= self.opts.ready_timeout {
                let _ = child.kill().await;
                let _ = child.wait().await;
                return Err(unavailable(
                    LocalModelReason::StartFailed,
                    format!("{} 秒以内に準備ができませんでした", self.opts.ready_timeout.as_secs()),
                ));
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

impl LocalModelHost for LocalServers {
    fn endpoint<'a>(&'a self, target: &'a LocalTarget) -> EndpointFuture<'a> {
        Box::pin(self.acquire(target))
    }
}

impl Running {
    fn endpoint(&self, lease: tokio::sync::OwnedRwLockReadGuard<()>) -> LocalEndpoint {
        LocalEndpoint {
            base_url: format!("http://127.0.0.1:{}/v1", self.port),
            api_key: self.key.clone(),
            lease: Box::new(lease),
        }
    }
}

/// 起こし方のうち、起こし直しても変わらないもの。
struct Launch<'a> {
    program: &'a Path,
    prefix: &'a [OsString],
    model_path: &'a Path,
    context_length: u32,
    /// 起こし始めたときの [`LocalServers::stops`]。変わったら切り上げる。
    stops: u64,
}

/// 閉じた引数の並び。`-lv 4` は GPU に載った層の行を出すため、`-ctk` / `-ctv` は会話の記憶を
/// 約半分にして GPU に載せるため。`--tools` / `--ui-mcp-proxy` / `--path` / `-hf` / `-mu` / `--models-dir` /
/// `--api-key` は渡さない（鍵は環境変数で渡す — コマンド行はプロセスの一覧から読める）。
pub fn server_args(model_path: &Path, port: u16, context_length: u32, cpu_only: bool) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["-m".into(), model_path.as_os_str().to_owned()];
    for arg in [
        "--host",
        "127.0.0.1",
        "--port",
        &port.to_string(),
        "--offline",
        "-c",
        &context_length.to_string(),
        "-np",
        "1",
        "--jinja",
        "--cors-origins",
        "localhost",
        "-lv",
        "4",
        "-ctk",
        "q8_0",
        "-ctv",
        "q8_0",
    ] {
        args.push(arg.into());
    }
    if cpu_only {
        args.push("--device".into());
        args.push("none".into());
    }
    args
}

async fn shut(mut running: Running) {
    let _ = running.child.kill().await;
    let _ = running.child.wait().await;
    note!(
        "server: model={} event=stop port={} ms=0",
        running.model.label(),
        running.port
    );
}

impl StartFailure {
    fn into_unavailable(self) -> LocalModelUnavailable {
        match self {
            Self::Crashed(err) | Self::Unavailable(err) => err,
            // `start_on` が選び直しきって別の値に替えるので、ここへは来ない。
            Self::Bind => LocalModelUnavailable::new(LocalModelReason::StartFailed, "ポートを確保できませんでした"),
        }
    }
}

fn unavailable(reason: LocalModelReason, detail: impl std::fmt::Display) -> StartFailure {
    StartFailure::Unavailable(LocalModelUnavailable::new(reason, detail.to_string()))
}

/// 127.0.0.1 の空きポート。選んだ直後に手放すので、起こすまでの間に取られうる（bind に失敗したら選び直す）。
fn free_port() -> std::io::Result<u16> {
    let socket = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    Ok(socket.local_addr()?.port())
}

/// 起こすたびの鍵。UUID v4 を 2 つ（244 bit の乱数。扉の合鍵と同じ源）。
fn new_key() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

/// そのポートで答えているのが、いま起こした自分のサーバーで、準備も終わっているか。
///
/// `/health` は鍵なしで誰にでも答えるので、それだけでは**同じポートを取ったほかのプログラム**と見分けられない
/// （`free_port` は選んだポートをすぐ手放す）。取り違えると依頼文が相手へ渡るので、起動ごとの鍵が
/// 通り、**かつ鍵なしは断られる**ことまで見る（何にでも 200 を返す相手は、鍵が通るだけでは落とせない）。
/// 違えば準備中と同じに扱う — ポートを取られた自分の子は bind の失敗で終わり、呼び手がポートを選び直す。
async fn is_our_server(client: &reqwest::Client, root: &str, key: &str) -> bool {
    let ok = |sent: reqwest::Result<reqwest::Response>| sent.is_ok_and(|resp| resp.status().is_success());
    if !ok(client.get(format!("{root}/health")).send().await) {
        return false;
    }
    let models = format!("{root}/v1/models");
    let without_key = client.get(&models).send().await;
    if !without_key.is_ok_and(|resp| resp.status() == reqwest::StatusCode::UNAUTHORIZED) {
        return false;
    }
    ok(client.get(&models).bearer_auth(key).send().await)
}

/// `/health` を叩くクライアント。**プロキシを通さない** — システムのプロキシ設定が 127.0.0.1 へ向かう要求を
/// プロキシへ送ると、要求が端末の外へ出る。
fn health_client() -> reqwest::Client {
    reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap_or_default()
}

/// `server.log` を追記で開く。**上限を超えていたら空にしてから**使う — 追記だけだと、要求 1 本ごとに数百バイトずつ
/// 際限なく増える。見るのは起こすときだけ（書くのは子プロセスで、こちらは途中で切れない）。
fn open_server_log(path: &Path) -> std::io::Result<std::fs::File> {
    if std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_SERVER_LOG_BYTES) {
        std::fs::File::create(path)?;
    }
    std::fs::OpenOptions::new().create(true).append(true).open(path)
}

/// この起動で書かれた `server.log` の末尾（最大 16 KiB）。
fn read_log_tail(path: &Path, from: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else { return String::new() };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let start = from.max(len.saturating_sub(16 * 1024));
    if file.seek(SeekFrom::Start(start)).is_err() {
        return String::new();
    }
    let mut buf = Vec::new();
    let _ = file.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

/// この起動のログの頭（最大 1 MiB）。起動が終わった直後に 1 回だけ呼ぶ。
fn read_start_log(path: &Path, from: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    // 起動 1 回で書くのは 25〜50 KB（実測）。上限は読みすぎの歯止め。
    const MAX: u64 = 1024 * 1024;
    let Ok(mut file) = std::fs::File::open(path) else { return String::new() };
    if file.seek(SeekFrom::Start(from)).is_err() {
        return String::new();
    }
    let mut buf = Vec::new();
    let _ = file.take(MAX).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

/// `using device Vulkan0 (NVIDIA GeForce RTX 2080 SUPER) (0000:0a:00.0) - 7300 MiB free` の名前。複数なら ` / ` で繋ぐ。
/// 行の形は `b13604` の `src/llama.cpp` から（**実物のログではまだ確かめていない**）。読めなければ `None`。
fn parse_gpu_name(log: &str) -> Option<String> {
    let names: Vec<&str> = log
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once(": using device ")?;
            let (device, _) = rest.rsplit_once(" - ")?;
            let (_, described) = device.split_once(" (")?;
            let (name, _id) = described.rsplit_once(" (")?;
            name.strip_suffix(')')
        })
        .collect();
    (!names.is_empty()).then(|| names.join(" / "))
}

/// `offloaded 29/37 layers to GPU` と `Vulkan0 KV buffer size = …` を読む。
///
/// **前者だけでは決めない** — GPU が 1 つも無くても `29/29` と書く（Vulkan の無い Linux で実測）。CPU とみなすのは、
/// 会話の記憶が CPU だけにあり、**かつ全部載ったと書いてある**とき。記憶が CPU だけでも層が欠けていれば、GPU はあるのに
/// 載らなかった形（コンテキスト長が大きすぎる。RTX 2080 SUPER で `1/33` を実測）なので、載りきっていないと伝える。
fn parse_placement(log: &str) -> Placement {
    let mut layers = None;
    let mut kv = None;
    for line in log.lines() {
        if let Some((_, rest)) = line.split_once("offloaded ")
            && let Some((count, _)) = rest.split_once(" layers to GPU")
            && let Some((on, total)) = count.split_once('/')
            && let (Ok(on), Ok(total)) = (on.trim().parse::<u32>(), total.trim().parse::<u32>())
        {
            layers = Some((on, total));
        }
        if let Some((head, _)) = line.split_once(" KV buffer size")
            && let Some(device) = head.split_whitespace().last()
        {
            kv = Some(kv.unwrap_or(false) || !device.starts_with("CPU"));
        }
    }
    match (kv, layers) {
        (Some(false), Some((layers, total))) if layers < total => Placement::Gpu { layers, total },
        (Some(false), _) => Placement::Cpu { fell_back: false },
        (Some(true), Some((layers, total))) => Placement::Gpu { layers, total },
        _ => Placement::Unknown,
    }
}

/// 終わった理由をログの末尾から読む。
fn classify_exit(tail: &str) -> StartFailure {
    if tail.contains("couldn't bind HTTP server socket") {
        return StartFailure::Bind;
    }
    if let Some(line) = tail
        .lines()
        .find(|l| l.contains("error while loading shared libraries"))
    {
        // `…: error while loading shared libraries: libgomp.so.1: cannot open shared object file: …`
        let name = line
            .split("error while loading shared libraries:")
            .nth(1)
            .and_then(|rest| rest.split(':').next())
            .map(str::trim)
            .unwrap_or("");
        return unavailable(LocalModelReason::MissingLibrary, name);
    }
    let last = tail
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("サーバーが準備の前に終わりました");
    StartFailure::Crashed(LocalModelUnavailable::new(
        LocalModelReason::StartFailed,
        last.chars().take(300).collect::<String>(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_log_starts_over_only_past_the_limit() {
        use std::io::Write;
        let path = std::env::temp_dir().join(format!("ff-server-log-{}", std::process::id()));
        std::fs::write(&path, b"old\n").unwrap();
        writeln!(open_server_log(&path).unwrap(), "new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"old\nnew\n", "上限までは追記");
        std::fs::File::create(&path).unwrap().set_len(MAX_SERVER_LOG_BYTES + 1).unwrap();
        writeln!(open_server_log(&path).unwrap(), "new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new\n", "超えたら空から");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_arguments_are_a_closed_list() {
        let args = |cpu_only| -> Vec<String> {
            server_args(Path::new("m.gguf"), 4321, 8192, cpu_only)
                .into_iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        let mut expected = vec![
            "-m", "m.gguf", "--host", "127.0.0.1", "--port", "4321", "--offline", "-c", "8192", "-np", "1", "--jinja",
            "--cors-origins", "localhost", "-lv", "4", "-ctk", "q8_0", "-ctv", "q8_0",
        ];
        assert_eq!(args(false), expected, "装置は指定しない（llama.cpp が見つけたものを使う）");
        expected.extend(["--device", "none"]);
        assert_eq!(args(true), expected);
        let args = args(true);
        for forbidden in ["--tools", "--ui-mcp-proxy", "--path", "-hf", "-mu", "--models-dir", "--api-key"] {
            assert!(!args.iter().any(|a| a == forbidden), "{forbidden}");
        }
    }

    #[test]
    fn exits_are_classified_from_the_log_tail() {
        assert!(matches!(
            classify_exit("0.00.1 E srv start: couldn't bind HTTP server socket, hostname: 127.0.0.1, port: 1"),
            StartFailure::Bind
        ));
        let StartFailure::Unavailable(err) = classify_exit(
            "./llama-server: error while loading shared libraries: libgomp.so.1: cannot open shared object file: No such file or directory\n",
        ) else {
            panic!("bind ではない")
        };
        assert_eq!(err.reason, LocalModelReason::MissingLibrary);
        assert_eq!(err.detail, "libgomp.so.1");
        let StartFailure::Crashed(err) = classify_exit("a\nllama_model_load: error loading model\n\n") else {
            panic!("CPU で起こし直す対象")
        };
        assert_eq!(err.reason, LocalModelReason::StartFailed);
        assert_eq!(err.detail, "llama_model_load: error loading model");
    }

    /// 行は本物の `server.log` から写した（b13557。GPU = 内蔵 GPU と RTX 2080 SUPER、CPU = Vulkan の無い Linux）。
    #[test]
    fn the_layer_line_alone_does_not_mean_gpu() {
        let offloaded = "0.00.848.363 I load_tensors: offloaded 28/37 layers to GPU\n";
        let on_gpu = "0.01.939.858 I llama_kv_cache:    Vulkan0 KV buffer size =  1792.00 MiB\n";
        let on_cpu = "0.05.844.110 I llama_kv_cache:        CPU KV buffer size =   238.00 MiB\n";
        let gpu = Placement::Gpu { layers: 28, total: 37 };
        assert_eq!(parse_placement(&format!("{offloaded}{on_gpu}")), gpu);
        assert_eq!(parse_placement(&format!("{offloaded}{on_cpu}{on_gpu}")), gpu, "一部だけ載ると両方の行が出る");
        assert_eq!(parse_placement(&format!("{offloaded}{on_gpu}{on_cpu}")), gpu, "順序に寄りかからない");
        let all = "0.00.900.091 I load_tensors: offloaded 33/33 layers to GPU\n";
        assert_eq!(
            parse_placement(&format!("{all}{on_cpu}")),
            Placement::Cpu { fell_back: false },
            "GPU が無くても、全部載ったと書く"
        );
        assert_eq!(parse_placement(offloaded), Placement::Unknown);
        assert_eq!(parse_placement(on_gpu), Placement::Unknown);
        assert_eq!(parse_placement(""), Placement::Unknown);
    }

    /// GPU があるのに、記憶がまるごと CPU へ回った形。RTX 2080 SUPER・9B・コンテキスト長 1,048,576 の実物の行
    /// （2026-12-22）。「CPU で動いています」では、コンテキスト長が原因だと分からない。
    #[test]
    fn a_context_too_large_for_the_gpu_is_not_reported_as_cpu() {
        let log = "0.02.958.895 I load_tensors: offloaded 1/33 layers to GPU\n\
                   0.02.958.899 I load_tensors:   CPU_Mapped model buffer size =  4123.03 MiB\n\
                   0.02.958.901 I load_tensors:      Vulkan0 model buffer size =   795.72 MiB\n\
                   0.05.781.944 I llama_kv_cache:        CPU KV buffer size = 17408.00 MiB\n";
        assert_eq!(parse_placement(log), Placement::Gpu { layers: 1, total: 33 });
    }

    #[test]
    fn the_gpu_name_is_read_with_its_own_parentheses() {
        let log = "0.1 I llama_prepare_model_devices: using device Vulkan0 (Intel(R) Arc(TM) Graphics) (0000:00:02.0) - 7300 MiB free\n\
                   0.1 I llama_prepare_model_devices: skipping device Vulkan2 (X) with id a - already using device Vulkan0 (X) with the same id\n\
                   0.1 I llama_prepare_model_devices: using device Vulkan1 (NVIDIA GeForce RTX 2080 SUPER) (unknown id) - 7000 MiB free\n";
        assert_eq!(parse_gpu_name(log).as_deref(), Some("Intel(R) Arc(TM) Graphics / NVIDIA GeForce RTX 2080 SUPER"));
        assert_eq!(parse_gpu_name("offloaded 1/1 layers to GPU"), None);
    }

    /// 画面が読むワイヤの形。
    #[test]
    fn the_placement_wire_shape_is_frozen() {
        let json = |p: Placement| serde_json::to_value(p).unwrap();
        assert_eq!(json(Placement::Gpu { layers: 3, total: 4 }), serde_json::json!({ "device": "gpu", "layers": 3, "total": 4 }));
        assert_eq!(json(Placement::Cpu { fell_back: true }), serde_json::json!({ "device": "cpu", "fellBack": true }));
        assert_eq!(json(Placement::Unknown), serde_json::json!({ "device": "unknown" }));
    }

    #[test]
    fn keys_are_long_and_fresh() {
        let (a, b) = (new_key(), new_key());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
    }
}
