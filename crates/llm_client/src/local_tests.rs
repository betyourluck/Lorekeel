//! ローカルのモデル (spec 43) の PoC — 接続先の読み・設定・ワイヤの形・URL と鍵の差し込み・送り直し。

use std::io::{Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::config::{LlmConfig, Provider, ToolMode};
use crate::local::*;
use crate::{ChatMessage, Effort, LlmClient, LlmError};

const URL: &str = "local://unsloth/Qwen3.5-4B-GGUF/Qwen3.5-4B-IQ4_XS.gguf?ctx=16384";

/// 受けた要求 (先頭行と見出し・本文) を記録し、決めた応答を順に返す HTTP の受け口。
struct Stub {
    port: u16,
    seen: Arc<Mutex<Vec<(String, serde_json::Value)>>>,
}

fn stub(replies: Vec<(u16, String)>) -> Stub {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        for (status, body) in replies {
            let Ok((mut s, _)) = listener.accept() else { return };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            let (head, sent) = loop {
                let n = s.read(&mut chunk).unwrap_or(0);
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf).into_owned();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let len = head
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                        .unwrap_or(0);
                    if body.len() >= len {
                        break (head.to_string(), body.to_string());
                    }
                }
                if n == 0 {
                    break (text, String::new());
                }
            };
            log.lock().unwrap().push((head, serde_json::from_str(&sent).unwrap_or_default()));
            let _ = write!(
                s,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    Stub { port, seen }
}

fn answer(text: &str) -> (u16, String) {
    (200, serde_json::json!({ "choices": [{ "message": { "content": text }, "finish_reason": "stop" }] }).to_string())
}

/// 呼ばれた回数を数え、使っている印が落ちたかを見せるホスト。
struct FakeHost {
    port: u16,
    calls: AtomicUsize,
    lease: Arc<()>,
}

impl LocalModelHost for FakeHost {
    fn endpoint<'a>(&'a self, target: &'a LocalTarget) -> EndpointFuture<'a> {
        assert_eq!(target.context_length, 16384);
        let n = self.calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            Ok(LocalEndpoint {
                base_url: format!("http://127.0.0.1:{}/v1", self.port),
                api_key: format!("key-{n}"),
                lease: Box::new(Arc::clone(&self.lease)),
            })
        })
    }
}

fn client(port: u16) -> (LlmClient, Arc<FakeHost>) {
    let host = Arc::new(FakeHost { port, calls: AtomicUsize::new(0), lease: Arc::new(()) });
    let client = LlmClient::new(LlmConfig::new(URL, "", "Qwen3.5-4B")).unwrap().with_local_host(host.clone());
    (client, host)
}

#[test]
fn the_address_names_the_model_and_the_context_length() {
    let t = LocalTarget::parse(URL).unwrap().unwrap();
    assert_eq!(t.model.repo, "unsloth/Qwen3.5-4B-GGUF");
    assert_eq!(t.model.file, "Qwen3.5-4B-IQ4_XS.gguf");
    assert_eq!(t.context_length, 16384);
    let t = LocalTarget::parse("local://o/n/m.gguf").unwrap().unwrap();
    assert_eq!(t.context_length, DEFAULT_CONTEXT_LENGTH);
    for bad in ["local://", "local://o/m.gguf", "local://o/n/x/m.gguf", "local://o/n/m.bin", "local://o/n/m.gguf?ctx=0", "local://o/n/m.gguf?ctx=x", "local://o/n/m.gguf?port=1"] {
        assert!(LocalTarget::parse(bad).unwrap().is_err(), "{bad}");
    }
    assert!(LocalTarget::parse("http://localhost:11434/v1").is_none(), "自分で立てたサーバーは今までどおり");
}

/// 名前に他社のホスト名が入っていても、別のワイヤへ行かない。
#[test]
fn a_local_address_is_always_openai_compatible() {
    let url = "local://api.anthropic.com/api.llama.com/m.gguf";
    assert_eq!(Provider::detect(url), Provider::OpenAiCompat);
    assert_eq!(ToolMode::detect(url), ToolMode::Forced);
}

/// 要約だけローカル / 要約だけ外、のどちらでも時間切れが相手に合う。
#[test]
fn profiles_switch_the_timeout_with_the_place() {
    let cloud = LlmConfig::new("https://api.x.ai/v1", "k", "grok");
    let local = LlmConfig::new(URL, "", "Qwen3.5-4B");
    assert_eq!(cloud.request_timeout, Duration::from_secs(120));
    assert_eq!(local.request_timeout, Duration::from_secs(LOCAL_TIMEOUT_SECS));
    let s = |base: &LlmConfig, url: &str| {
        LlmConfig::summary_overrides(base, Some(url.into()), None, Some("m".into()), None).unwrap().unwrap()
    };
    assert_eq!(s(&cloud, URL).request_timeout, Duration::from_secs(LOCAL_TIMEOUT_SECS));
    assert_eq!(s(&local, "https://api.x.ai/v1").request_timeout, Duration::from_secs(120));
    let mut custom = cloud.clone();
    custom.request_timeout = Duration::from_secs(300);
    assert_eq!(s(&custom, "https://api.openai.com/v1").request_timeout, Duration::from_secs(300), "同じ側なら継ぐ");
}

#[tokio::test]
async fn each_call_asks_the_host_and_holds_the_lease_until_answered() {
    let stub = stub(vec![answer("一"), answer("二")]);
    let (client, host) = client(stub.port);
    assert_eq!(client.generate(vec![ChatMessage::user("x")]).await.unwrap(), "一");
    assert_eq!(client.generate(vec![ChatMessage::user("x")]).await.unwrap(), "二");
    let seen = stub.seen.lock().unwrap();
    assert!(seen[0].0.starts_with("POST /v1/chat/completions"), "{}", seen[0].0);
    assert!(seen[0].0.to_ascii_lowercase().contains("bearer key-0"), "{}", seen[0].0);
    assert!(seen[1].0.to_ascii_lowercase().contains("bearer key-1"), "起こし直したら次の呼び出しから新しい鍵");
    assert_eq!(Arc::strong_count(&host.lease), 1, "答え終わったら印を放す");
}

/// Qwen3.5 の chat template は、先頭以外の system を 500 で断る (spec 43 の実測)。
#[tokio::test]
async fn a_local_request_carries_one_system_message_and_shallow_thinking() {
    let stub = stub(vec![answer("x"), answer("x")]);
    let (client, _) = client(stub.port);
    let messages = vec![
        ChatMessage::system("規則"),
        ChatMessage::system("あらすじ"),
        ChatMessage::user("行動"),
        ChatMessage::system("提出の形"),
    ];
    client.generate(messages.clone()).await.unwrap();
    let body = stub.seen.lock().unwrap()[0].1.clone();
    assert_eq!(
        body["messages"],
        serde_json::json!([
            { "role": "system", "content": "規則\n\nあらすじ" },
            { "role": "user", "content": "行動\n\n提出の形" }
        ])
    );
    assert_eq!(
        body["chat_template_kwargs"],
        serde_json::json!({ "enable_thinking": false, "reasoning_effort": "low" })
    );

    let mut config = client.config().clone();
    config.effort = Some(Effort::Max);
    let deep = LlmClient::new(config)
        .unwrap()
        .with_local_host(Arc::new(FakeHost { port: stub.port, calls: AtomicUsize::new(0), lease: Arc::new(()) }));
    deep.generate(messages).await.unwrap();
    assert_eq!(
        stub.seen.lock().unwrap()[1].1["chat_template_kwargs"],
        serde_json::json!({ "enable_thinking": true, "reasoning_effort": "xhigh" })
    );
}

/// ローカル以外への要求は変えない。
#[tokio::test]
async fn a_remote_request_keeps_its_messages_and_gets_no_extra_key() {
    let stub = stub(vec![answer("x")]);
    let client = LlmClient::new(LlmConfig::new(format!("http://127.0.0.1:{}/v1", stub.port), "k", "m")).unwrap();
    client
        .generate(vec![ChatMessage::system("a"), ChatMessage::system("b"), ChatMessage::user("c")])
        .await
        .unwrap();
    let body = stub.seen.lock().unwrap()[0].1.clone();
    assert_eq!(body["messages"].as_array().unwrap().len(), 3);
    assert!(body.get("chat_template_kwargs").is_none());
}

/// 途中で落ちたサーバーへ同じ URL で撃ち直しても届かない。次の呼び出しで起こし直す。
#[tokio::test]
async fn a_dead_server_is_not_retried_within_the_call() {
    // 受けてすぐ切る = 答えている途中で落ちたサーバー。
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&hits);
    std::thread::spawn(move || {
        while let Ok((s, _)) = listener.accept() {
            count.fetch_add(1, Ordering::SeqCst);
            drop(s);
        }
    });
    let (client, host) = client(port);
    let err = client.generate(vec![ChatMessage::user("x")]).await.unwrap_err();
    assert!(matches!(err, LlmError::Http { .. }), "{err}");
    assert_eq!((host.calls.load(Ordering::SeqCst), hits.load(Ordering::SeqCst)), (1, 1));
}

#[tokio::test]
async fn without_a_host_the_reason_is_named() {
    let client = LlmClient::new(LlmConfig::new(URL, "", "m")).unwrap();
    let err = client.generate(vec![ChatMessage::user("x")]).await.unwrap_err();
    assert!(matches!(err, LlmError::LocalModel { reason: LocalModelReason::NotRunning, .. }), "{err}");
    assert!(!err.is_transient());
    assert!(err.to_string().contains("Qwen3.5-4B-IQ4_XS.gguf"), "{err}");
}

fn delta_answer() -> (u16, String) {
    let args = r#"{"narration":[{"text":"霧が晴れた。"}],"ops":[],"summary":"晴れた"}"#;
    let call = serde_json::json!({ "id": "c", "type": "function", "function": { "name": crate::EMIT_DELTA_TOOL, "arguments": args } });
    (200, serde_json::json!({ "choices": [{ "message": { "content": null, "tool_calls": [call] }, "finish_reason": "tool_calls" }] }).to_string())
}

/// llama-server は schema を文法にして出力を縛る。空の語りを許す schema だと `"narration":[]` が出る (spec 43 D9 の実測)。
#[tokio::test]
async fn a_local_delta_schema_requires_at_least_one_narration_segment() {
    let stub = stub(vec![delta_answer(), delta_answer()]);
    let (local, _) = client(stub.port);
    let delta = local.generate_delta(vec![ChatMessage::user("x")]).await.unwrap();
    assert_eq!(delta.narration.raw_text(), "霧が晴れた。");
    let remote = LlmClient::new(LlmConfig::new(format!("http://127.0.0.1:{}/v1", stub.port), "k", "m")).unwrap();
    remote.generate_delta(vec![ChatMessage::user("x")]).await.unwrap();

    let seen = stub.seen.lock().unwrap();
    let schema = |i: usize| seen[i].1["tools"][0]["function"]["parameters"].clone();
    let (mut local, remote) = (schema(0), schema(1));
    assert_eq!(local["properties"]["narration"]["type"], "array");
    assert_eq!(local["properties"]["narration"]["minItems"], 1);
    assert!(local["required"].as_array().is_some_and(|r| r.contains(&"narration".into())), "{}", local["required"]);

    // 外へ送る schema は今までどおりで、ローカルとの違いはこの 2 か所だけ。
    assert!(remote["properties"]["narration"].get("minItems").is_none());
    assert!(!remote["required"].as_array().is_some_and(|r| r.contains(&"narration".into())));
    local["properties"]["narration"].as_object_mut().unwrap().remove("minItems");
    let left: Vec<_> = local["required"].as_array().unwrap().iter().filter(|v| *v != "narration").cloned().collect();
    match remote.get("required") {
        Some(_) => local["required"] = left.into(),
        None => {
            assert!(left.is_empty());
            local.as_object_mut().unwrap().remove("required");
        }
    }
    assert_eq!(local, remote);
}

/// 語りの道具でないものには触らない (AI 編集・抽出の道具にも `narration` という欄はありうる)。
#[tokio::test]
async fn other_tools_keep_their_schema_on_a_local_model() {
    let stub = stub(vec![(200, serde_json::json!({ "choices": [{ "message": { "content": null, "tool_calls": [
        { "id": "c", "type": "function", "function": { "name": "other", "arguments": "{}" } }
    ] }, "finish_reason": "tool_calls" }] }).to_string())]);
    let (local, _) = client(stub.port);
    let schema = serde_json::json!({ "type": "object", "properties": { "narration": { "type": "array", "items": { "type": "string" } } } });
    local.generate_structured::<serde_json::Value>(vec![ChatMessage::user("x")], "other", "d", schema.clone()).await.unwrap();
    assert_eq!(stub.seen.lock().unwrap()[0].1["tools"][0]["function"]["parameters"], schema);
}
