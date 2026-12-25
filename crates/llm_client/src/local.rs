//! この端末で動かすローカルのモデル (spec 43・data_contract `LocalLlm`)。
//!
//! ワイヤは今の OpenAI 互換のまま — **新しいのは URL と鍵の引き方だけ**。サーバーは起こすたびにポートと
//! 鍵が変わるので、設定に書けるのは「どのモデルか」までで、それを接続先の文字列 `local://…` で表す。
//! 実際の URL と鍵は [`crate::LlmClient`] が呼び出しのたびに [`LocalModelHost::endpoint`] で引く。
//!
//! サーバーを起こす・止める・ポートを選ぶのはホスト (app の `local_llm` crate) の仕事で、ここは知らない。

use std::any::Any;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};

/// ローカルのモデルを指す接続先の先頭。
pub const LOCAL_SCHEME: &str = "local://";
/// `?ctx=` が無いときのコンテキスト長。GM の入力の実績は最大 約 30,500 トークン (spec 43)。
pub const DEFAULT_CONTEXT_LENGTH: u32 = 32_768;
/// ローカルのときの時間切れの既定 (秒)。CPU だけの端末では入力の処理だけで何分もかかる。
pub const LOCAL_TIMEOUT_SECS: u64 = 1_800;

/// Hugging Face の repo (`owner/name`) とファイル名。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct LocalModelRef {
    pub repo: String,
    pub file: String,
}

impl LocalModelRef {
    /// 表示とエラーに使う名前。
    pub fn label(&self) -> String {
        format!("{}/{}", self.repo, self.file)
    }
}

/// `local://<owner>/<name>/<file>.gguf?ctx=N` の中身。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalTarget {
    pub model: LocalModelRef,
    pub context_length: u32,
}

/// 接続先がローカルのモデルを指すか。
pub fn is_local_url(base_url: &str) -> bool {
    base_url.trim().starts_with(LOCAL_SCHEME)
}

impl LocalTarget {
    /// 接続先の文字列を読む。ローカルでなければ `None`、形が違えば `Err` (理由の文)。
    /// 名前に使える字の検査はパスを組む側 (ホスト) が持つ。
    pub fn parse(base_url: &str) -> Option<Result<Self, String>> {
        let rest = base_url.trim().strip_prefix(LOCAL_SCHEME)?;
        Some(Self::parse_rest(rest))
    }

    fn parse_rest(rest: &str) -> Result<Self, String> {
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let parts: Vec<&str> = path.split('/').collect();
        let [owner, name, file] = parts[..] else {
            return Err("ローカルのモデルの接続先は local://<owner>/<name>/<ファイル名>.gguf の形で書きます".into());
        };
        if owner.is_empty() || name.is_empty() || !file.to_ascii_lowercase().ends_with(".gguf") {
            return Err("ローカルのモデルの接続先は local://<owner>/<name>/<ファイル名>.gguf の形で書きます".into());
        }
        let mut context_length = DEFAULT_CONTEXT_LENGTH;
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            context_length = pair
                .strip_prefix("ctx=")
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| format!("ローカルのモデルの接続先の '{pair}' を解釈できません (ctx=<1 以上の整数>)"))?;
        }
        Ok(Self {
            model: LocalModelRef { repo: format!("{owner}/{name}"), file: file.to_string() },
            context_length,
        })
    }
}

/// ローカルのモデルを使えない理由。**閉じた値**。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalModelReason {
    /// サーバーを起こす側が居ない (CLI など)。
    NotRunning,
    /// 起こしたが、準備ができる前に終わった・待ちの上限を超えた。
    StartFailed,
    /// 推論サーバーをまだ取得していない (この OS 向けが無い場合も)。
    MissingRuntime,
    /// モデルのファイルがこの端末に無い。
    MissingModel,
    /// サーバーが必要とするシステムのライブラリが無い。
    MissingLibrary,
}

impl LocalModelReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotRunning => "not_running",
            Self::StartFailed => "start_failed",
            Self::MissingRuntime => "missing_runtime",
            Self::MissingModel => "missing_model",
            Self::MissingLibrary => "missing_library",
        }
    }

    /// 次の一手まで言う文 (他の `LlmError` と同じく日本語)。
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::NotRunning => "ここではローカルのモデルを動かせません (アプリから使ってください)",
            Self::StartFailed => {
                "推論サーバーを起動できませんでした (設定 → AIモデル → ローカルモデル で、コンテキスト長を下げるか GPU の使用を切ると動くことがあります)"
            }
            Self::MissingRuntime => "推論サーバーがありません (設定 → AIモデル → ローカルモデル で取得してください)",
            Self::MissingModel => "モデルのファイルがありません (設定 → AIモデル → ローカルモデル でダウンロードしてください)",
            Self::MissingLibrary => "推論サーバーに必要なシステムのライブラリがありません",
        }
    }
}

/// 使えなかった理由。`detail` はホストが見た事実で、**鍵と URL を入れない**。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalModelUnavailable {
    pub reason: LocalModelReason,
    pub detail: String,
}

impl LocalModelUnavailable {
    pub fn new(reason: LocalModelReason, detail: impl Into<String>) -> Self {
        Self { reason, detail: detail.into() }
    }
}

/// 起こしたサーバーへの入口。**メモリにだけ住む**。
pub struct LocalEndpoint {
    /// `http://127.0.0.1:<port>/v1`。
    pub base_url: String,
    /// 起こすたびに作る乱数の鍵。
    pub api_key: String,
    /// 使っている印。**答え終わるまで持つ** — 持っている間、ホストはこのサーバーを別のモデルへ替えない。
    pub lease: Box<dyn Any + Send + Sync>,
}

impl std::fmt::Debug for LocalEndpoint {
    // 鍵をログや panic の文に出さない。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalEndpoint")
            .field("base_url", &self.base_url)
            .field("api_key", &"<redacted>")
            .finish()
    }
}

pub type EndpointFuture<'a> =
    Pin<Box<dyn Future<Output = Result<LocalEndpoint, LocalModelUnavailable>> + Send + 'a>>;

/// ローカルのモデルのサーバーを持つ側。
pub trait LocalModelHost: Send + Sync {
    /// そのモデルのサーバーへの入口を返す。**動いていなければ起こす**。
    fn endpoint<'a>(&'a self, target: &'a LocalTarget) -> EndpointFuture<'a>;
}

static HOST: OnceLock<Arc<dyn LocalModelHost>> = OnceLock::new();

/// プロセスで 1 つのホストを登録する (app の起動時に 1 回)。2 回目以降は `false` で、何も変えない。
///
/// 設定に載せずプロセスに 1 つ置くのは、`LlmClient` を作る場所が app に 8 つあり、1 つでも渡し忘れると
/// 「その役割だけローカルのモデルを使えない」が静かに生まれるため。
pub fn install_local_host(host: Arc<dyn LocalModelHost>) -> bool {
    HOST.set(host).is_ok()
}

pub(crate) fn installed_host() -> Option<Arc<dyn LocalModelHost>> {
    HOST.get().cloned()
}
