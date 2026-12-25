//! OpenAI 互換 adapter (GPT / Grok / さくら / ローカル互換サーバ) — spec 12 Phase A。
//!
//! canonical ⇄ wire の **encode/decode 純関数**。HTTP・リトライ・認証・sticky ヘッダ
//! (`x-grok-conv-id` #45) は client 核が担い、ここは形の翻訳だけを持つ
//! (壊れるのは ser/de なので PoC で固める)。

use crate::canonical::{ChatRequest, ChatResponse, Finish, ToolCall, ToolChoice, Usage};
use crate::config::{Effort, ToolMode};
use crate::error::LlmError;
use crate::wire::{self, ChatMessage, Role};

/// canonical → OpenAI 互換 wire。
///
/// [`ToolMode`] の三値がここで形になる:
/// - [`Forced`](ToolMode::Forced): tools + 名前指定の `tool_choice` (既定・構造化出力の主経路)
/// - [`Auto`](ToolMode::Auto): tools + 素の `"auto"` (Meta は他の値を 400 で拒む)
/// - [`Off`](ToolMode::Off): tools を送らず schema を載せた [`json_instruction`] を
///   **messages 末尾の system** として積む (#29 さくら AI Engine / ローカル互換)
pub(crate) fn encode(req: &ChatRequest, mode: ToolMode) -> wire::ChatRequest {
    let mut messages = req.messages.clone();
    // 単一ツール強制 (emit_delta) の周だけ schema を prompt に載せる。spec 29 の編集ループ
    // (`ToolChoice::Auto`・複数ツール) では tools[0] の schema を「JSON で提出せよ」と
    // 言うのは誤りなので出さない。既存呼び出し (generate_structured) は常に Specific =
    // バイト列不変 (golden)。
    let single_forced = matches!(req.tool_choice, ToolChoice::Specific(_));
    let (tools, tool_choice) = if req.tools.is_empty() {
        (Vec::new(), None)
    } else if mode == ToolMode::Off {
        messages.push(wire::ChatMessage::system(json_instruction(
            &req.tools[0].parameters,
        )));
        (Vec::new(), None)
    } else {
        let tools: Vec<_> = req
            .tools
            .iter()
            .map(|t| wire::Tool {
                kind: wire::ToolKind::Function,
                function: wire::FunctionDef {
                    name: t.name.clone(),
                    description: t.description.clone(),
                    parameters: t.parameters.clone(),
                },
            })
            .collect();
        // Auto では**強制せず必ず "auto"** — 名前指定も "required" も通らないサーバがある。
        // 提示するツールが emit_delta 1 本だけなので選択肢は実質 1 つで、呼ばなかった場合は
        // GM_SYSTEM の提出行 + parse::extract のフェンス JSON フォールバックが受ける。
        // Auto では**モデルがツールを使わない道を選べる** — 実機 (Meta) はツール定義を
        // 見た上で content に JSON を書き、しかも schema を知らないので `ops` を配列でなく
        // 文字列にした。ツールを提示するだけでは形は伝わらないので、Auto でも schema を
        // prompt に載せる (Off の json_instruction とは**文面が違う** — あちらは
        // 「このサーバはツール非対応」と言い切るので、Auto でそのまま使うとツール利用を
        // 自分で妨げる)。末尾に積むので安定プレフィックスは動かない = キャッシュ影響なし。
        if mode == ToolMode::Auto && single_forced {
            messages.push(wire::ChatMessage::system(tool_or_json_instruction(
                &req.tools[0].parameters,
            )));
        }
        let choice = match (mode, &req.tool_choice) {
            (ToolMode::Auto, _) => Some(wire::ToolChoice::auto()),
            // v1 の利用は Specific (単一ツール強制) のみ。Auto/Required/None は送らない
            // (= サーバ既定)。
            (_, ToolChoice::Specific(name)) => Some(wire::ToolChoice::force(name.clone())),
            _ => None,
        };
        (tools, choice)
    };
    // 出力上限は常に片方の欄だけで送る (欄名の選択は uses_max_completion_tokens)。
    let (max_tokens, max_completion_tokens) = if uses_max_completion_tokens(&req.model) {
        (None, Some(req.max_tokens))
    } else {
        (Some(req.max_tokens), None)
    };
    wire::ChatRequest {
        model: req.model.clone(),
        messages: messages.iter().map(encode_message).collect(),
        temperature: req.temperature,
        max_tokens,
        max_completion_tokens,
        reasoning_effort: reasoning_effort(&req.model, req.effort, !tools.is_empty()),
        tools,
        tool_choice,
        chat_template_kwargs: None,
    }
}

/// ローカルのモデル (spec 43) へ送る形に直す。**外の接続先への要求には掛けない。**
///
/// - **system は先頭に 1 本だけ**: Qwen3.5 の chat template は、2 本目 (あらすじ) と末尾 (JSON 指示) の
///   system を `System message must be at the beginning.` で断る (500)。先頭の群は 1 本に、
///   以後の system は直前の user の末尾へ足す。
/// - **思考の深さを必ず言う**: 言わないと、思考だけで出力上限を使い切って呼び出しが出ない。止め方は
///   モデルで違う (Qwen = `enable_thinking` / Glimmer = `reasoning_effort` だけが効く) が、template は
///   知らない引数を無視するので、両方送ればモデルを見分けなくてよい。
/// - **語りは 1 段以上**: [`require_narration`]。
pub(crate) fn adapt_for_local(req: &mut wire::ChatRequest, effort: Option<Effort>) {
    let mut out: Vec<wire::OaiMessage> = Vec::with_capacity(req.messages.len());
    for mut m in std::mem::take(&mut req.messages) {
        if m.role == Role::System {
            let only_system = out.len() == 1 && out[0].role == Role::System;
            match out.last_mut() {
                Some(last) if only_system || last.role == Role::User => {
                    let head = last.content.take().unwrap_or_default();
                    last.content = Some(format!("{head}\n\n{}", m.content.unwrap_or_default()));
                    continue;
                }
                None => {}
                Some(_) => m.role = Role::User,
            }
        }
        out.push(m);
    }
    req.messages = out;
    for tool in &mut req.tools {
        if tool.function.name == crate::EMIT_DELTA_TOOL {
            require_narration(&mut tool.function.parameters);
        }
    }
    let depth = match effort {
        None | Some(Effort::Low) => "low",
        Some(Effort::Medium) => "medium",
        Some(Effort::High) => "high",
        Some(Effort::XHigh) | Some(Effort::Max) => "xhigh",
    };
    req.chat_template_kwargs = Some(serde_json::json!({
        "enable_thinking": effort.is_some(),
        "reasoning_effort": depth,
    }));
}

/// `emit_delta` の schema で、`narration` を必須かつ 1 段以上にする。
///
/// llama-server は schema を文法にして出力を縛るので、許した形は出るし、禁じた形は出ない。元の schema は
/// 語りの省略も空配列も許し、小さいモデルは `"narration":[]` + `summary` だけを出す (spec 43 D9 の実測)。
/// 空の文字列は防げないので、受け止めるのは今までどおり `RejectReason::EmptyNarration`。
fn require_narration(schema: &mut serde_json::Value) {
    let Some(narration) = schema.pointer_mut("/properties/narration").and_then(|n| n.as_object_mut()) else {
        return;
    };
    narration.insert("minItems".into(), 1.into());
    if let Some(root) = schema.as_object_mut() {
        let required = root.entry("required").or_insert_with(|| serde_json::json!([]));
        if let Some(list) = required.as_array_mut().filter(|l| !l.iter().any(|v| v == "narration")) {
            list.push("narration".into());
        }
    }
}

/// アグリゲータの `vendor/model` 表記から**素のモデル名**を取り出す (純粋)。
///
/// OpenRouter 等の中継は `openai/gpt-5.6-luna` / `x-ai/grok-4.3` / `meta-llama/llama-4-maverick`
/// のように**ベンダー接頭辞**を付ける。送り分け 3 軸のうち**モデル名で判定する 2 軸**
/// (出力上限の欄名 / reasoning_effort) は素の名前を前提に書かれているので、
/// 接頭辞が付いた瞬間に**全部素通りして既定へ落ちる** — gpt-5 系なら旧欄 `max_tokens` を
/// 送って 400 (#76)、思考も明示しないので併用でまた 400 (#77)、grok なら思考が
/// max_tokens を食い潰す。**中継を挟むと、直接なら踏まない罠を踏み直す。**
///
/// 最後の `/` 以降を採る。区切りが無ければそのまま (直接続の既存動作は 1 バイトも変わらない)。
/// ローカルサーバがパス風のモデル名 (`models/foo.gguf`) を使っていても、
/// 剥がした結果がどの族にも一致しないので**害は無い** (判定が緩む方向にしか動かない)。
fn bare_model(model: &str) -> &str {
    model.rsplit('/').next().unwrap_or(model)
}

/// OpenAI の o 系推論モデルか (o1 / o3 / o4-mini ...)。
fn is_o_series(model: &str) -> bool {
    model.starts_with('o') && model.chars().nth(1).is_some_and(|c| c.is_ascii_digit())
}

/// OpenAI の gpt 系で、世代番号が 5 以上か (gpt-5.6-luna / gpt-6-luna / gpt-7 ...)。
///
/// gpt-5 系の 2 つの制約 (旧欄 `max_tokens` の拒否 / tools と思考の併用の拒否) は gpt-6 系にも
/// そのまま掛かっている (2026-10-14 実 API)。当初は `starts_with("gpt-5")` で判定しており、
/// `gpt-6-luna` が素通りしてターン開始直後に 400 になった。**モデル名を列挙せず世代番号で切る**
/// — 次の世代が出ても直さずに済む (Opus 5.5 の tool_choice と同じく、一覧は次のモデルで古くなる)。
/// `gpt-` の直後が数字でない派生名 (`gpt-oss-120b` = 互換サーバのモデル) は対象外。
fn is_gpt_five_or_later(model: &str) -> bool {
    let Some(rest) = model.strip_prefix("gpt-") else { return false };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse::<u32>().is_ok_and(|generation| generation >= 5)
}

/// 出力上限をどちらの欄名で送るかを決める (純粋)。
///
/// gpt-5 以降の gpt 系と o 系は思考トークンを含めて上限を管理する方式へ移っており、旧欄 `max_tokens` を
/// 送ると 400 `unsupported_parameter` で拒否する。**全面置換にしない** — 互換サーバ
/// (llama.cpp / vLLM / gpt-oss 系) には新欄を知らないものがあり、旧欄を落とすと今度は
/// そちらの上限が消える。`reasoning_effort` と同じくモデル名で送り分ける。
pub(crate) fn uses_max_completion_tokens(model: &str) -> bool {
    let model = bare_model(model);
    is_gpt_five_or_later(model) || is_o_series(model)
}

/// `reasoning_effort` を送るかどうかと、その値を決める (純粋)。
///
/// **推論制御を持つモデルにだけ送る** — 他モデルへ送るとキーを解釈できず 400 になる。
///
/// `sends_function_tools` は**この周で `tools` を実際に送るか**。gpt-5 以降の gpt 系は
/// `/v1/chat/completions` で「function tools と思考の併用」を拒むため、その周だけ
/// `"none"` で固定する (下の分岐)。
///
/// - **gpt-5 以降 (gpt-6 系も実測で同じ) + tools**: `"none"` を**明示**する。**キーを省いても回避できない** —
///   省くとサーバ側の既定の思考が効き、同じ 400 (`Function tools with reasoning_effort
///   are not supported`) になる。エラー本文が挙げる逃げ道 2 つのうち「`/v1/responses` へ
///   移る」は Chat Completions とは別 API でワイヤをもう 1 本持つことになるので採らない。
///   **tools を送らない周では触らない** — 制約は併用に掛かっており思考自体ではないので、
///   一律に止めるとツール無しの生成 (あらすじ要約等) の思考まで殺す。
/// - **Grok (4.3 / 4.5)**: 対象モデルには既定で送る (opt-out)。未送出だと xAI 側の既定
///   (4.3 = 常時思考 / 4.5 = high) が適用され、思考が max_tokens (合算上限) を食い潰して
///   空デルタ/タイムアウトになる (grok-4.3 実測、spec 12 Phase D)。
/// - **o 系**: 未設定なら `low`。
/// - それ以外 (grok-4-1-fast 系・gpt-4o・ローカル互換): 送らない。
///
/// LLM_EFFORT 明示は尊重し、xhigh/max は未対応プロバイダ向けに `high` へ丸める。
pub(crate) fn reasoning_effort(
    model: &str,
    effort: Option<Effort>,
    sends_function_tools: bool,
) -> Option<&'static str> {
    let model = bare_model(model);
    if is_gpt_five_or_later(model) {
        return sends_function_tools.then_some("none");
    }
    let is_43 = model.starts_with("grok-4.3");
    let is_45 = model.starts_with("grok-4.5");
    if !is_43 && !is_45 && !is_o_series(model) {
        return None;
    }
    Some(match effort {
        None => {
            if is_43 {
                "none"
            } else {
                "low"
            }
        }
        Some(Effort::Low) => "low",
        Some(Effort::Medium) => "medium",
        Some(Effort::High) | Some(Effort::XHigh) | Some(Effort::Max) => "high",
    })
}

/// 出力上限で何も成立しなかった応答の検出 (spec 12 Phase D・rev4 Should c の判定条件を継承)。
///
/// **text 空 かつ tool_calls 空 かつ finish == Length** のときだけ
/// [`LlmError::OutputTruncated`] にする。原因は 2 通り — 推論モデルが budget を全部思考に
/// 使い切った場合と、生成物 (長い narration・大きな ops 配列) が上限で切れた場合。
///
/// **どちらも同じ入力なら同じ所で切れる**ので、以前のように `EmptyResponse` へ畳んで
/// 一過性 (再抽選) に乗せない — バックオフと課金だけが増え、画面には「空の応答」としか
/// 出ないので受領者が上限に当たったことに辿り着けない。`limit` を載せるのは、次の一手が
/// 「LLM_MAX_TOKENS をいくつまで上げるか」だから (現在値が分からないと上げ幅を決められない)。
///
/// length 以外の空 (通常の空応答) はここでは弾かない — 従来どおり generate / extract が surface。
pub(crate) fn reject_empty_reasoning(
    resp: ChatResponse,
    limit: u32,
) -> Result<ChatResponse, LlmError> {
    let text_empty = resp.text.as_deref().map_or(true, |t| t.trim().is_empty());
    if text_empty && resp.tool_calls.is_empty() && resp.finish == Finish::Length {
        return Err(LlmError::OutputTruncated { limit });
    }
    Ok(resp)
}

/// 400 の本文が `tool_choice` を名指ししているか (純粋)。
///
/// Meta は `only "auto" is supported for \`tool_choice\`. "none", "required", and named
/// function choices are not currently supported` と返す (`param: "tool_choice"`)。
/// **本文とパラメータ名の両方を見ない** — 互換サーバはエラー JSON の形が揃っておらず、
/// `param` を持たないものがあるので、部分文字列一致のほうが射程が広い。
/// 誤検知しても代償は「一段降格して 1 回再送する」だけで、降格先でも通れば実害はない。
pub(crate) fn blames_tool_choice(body: &str) -> bool {
    body.to_ascii_lowercase().contains("tool_choice")
}

/// OpenAI 互換 wire → canonical。
///
/// canonical の 1 発話 → OpenAI 互換 wire (spec 29 Phase A、Fuseforks `openai_compat.rs` の写経)。
/// ツール結果 = `role: "tool"` + `tool_call_id` / ツールを呼んだ assistant = `tool_calls`
/// (`arguments` は JSON 文字列へ) + 本文は空なら省く / それ以外 = 本文だけ (従来と同一バイト)。
pub(crate) fn encode_message(m: &ChatMessage) -> wire::OaiMessage {
    if m.role == Role::Tool {
        return wire::OaiMessage {
            role: Role::Tool,
            content: Some(m.content.clone()),
            tool_calls: Vec::new(),
            tool_call_id: m.tool_call_id.clone(),
        };
    }
    let tool_calls: Vec<wire::OaiRequestToolCall> = m
        .tool_calls
        .iter()
        .map(|c| wire::OaiRequestToolCall {
            id: c.id.clone(),
            kind: wire::ToolKind::Function,
            function: wire::OaiFunctionCall { name: c.name.clone(), arguments: c.args.to_string() },
        })
        .collect();
    let content = if tool_calls.is_empty() || !m.content.is_empty() {
        Some(m.content.clone())
    } else {
        None
    };
    wire::OaiMessage { role: m.role.clone(), content, tool_calls, tool_call_id: None }
}

/// tool_calls の arguments (**JSON 文字列**) はここで **1 回だけ** parse して以後は
/// オブジェクトとして運ぶ (写経元 D2 — 二重エンコード/未パースの取り違えを境界で殺す)。
/// 壊れた arguments は **raw を保持した** Parse エラー (#34 同型・再生成の燃料)。
pub(crate) fn decode(resp: wire::ChatResponse) -> Result<ChatResponse, LlmError> {
    let usage = resp
        .usage
        .as_ref()
        .map(|u| Usage {
            cost_usd: None,
            prompt: u.prompt_tokens,
            completion: u.completion_tokens,
            cache_read: u
                .prompt_tokens_details
                .as_ref()
                .map(|d| d.cached_tokens)
                .unwrap_or(0),
        })
        .unwrap_or_default();

    let Some(choice) = resp.choices.into_iter().next() else {
        return Ok(ChatResponse { text: None, tool_calls: Vec::new(), finish: Finish::Other, usage });
    };

    let finish = match choice.finish_reason.as_deref() {
        Some("stop") => Finish::Stop,
        Some("tool_calls") => Finish::ToolUse,
        Some("length") => Finish::Length,
        _ => Finish::Other,
    };

    let mut tool_calls = Vec::new();
    for call in choice.message.tool_calls {
        let raw = call.function.arguments;
        let args = serde_json::from_str(&raw)
            .map_err(|source| LlmError::Parse { source, raw: raw.clone() })?;
        tool_calls.push(ToolCall {
            id: call.id.unwrap_or_default(),
            name: call.function.name.unwrap_or_default(),
            args,
            thought_signature: None,
        });
    }

    Ok(ChatResponse { text: choice.message.content, tool_calls, finish, usage })
}

/// `ToolMode::Auto` 用の指示文。**ツール利用を第一に促しつつ**、使わなかった場合の形も
/// 示す (`tool_choice` を強制できないサーバでは、モデルが content に書く道を選べるため)。
///
/// `ops` が配列であることを名指しするのは、実機の崩れが**まさにそこ**だったから
/// (Meta が `"ops": "\n"` を出した — schema を知らないまま tool 定義の形を推測した結果)。
/// `parse::fix_ops_as_string` (#40) が救済する崩れだが、**救済に頼る前に起こさせない**。
pub(crate) fn tool_or_json_instruction(schema: &serde_json::Value) -> String {
    format!(
        "出力の形式について: ツール `emit_delta` が使えます。**可能な限りツール呼び出しで提出**してください。\
        このサーバはツールの強制指定に対応していないため、ツールを使わずに本文で返す場合は、\
        次の JSON Schema に厳密に従う JSON オブジェクトを **1つだけ** 出力し、前置き・説明・\
        コードフェンスのラベル等を含めないでください。**`ops` は必ず配列です — 変化が無いターンは \
        `\"ops\": []` と書き、文字列や null にしないでください。**\n\
        JSON Schema:\n{}",
        serde_json::to_string(schema).unwrap_or_default()
    )
}

/// no-tools モードで「schema に従う JSON だけを出力せよ」と指示する system メッセージ本文。
/// tool_choice 非対応サーバ (さくら AI Engine / ローカル OpenAI 互換) 向け。schema は単一真実源。
pub(crate) fn json_instruction(schema: &serde_json::Value) -> String {
    format!(
        "重要: このサーバはツール呼び出し (function calling) に対応していません。\
        応答は次の JSON Schema に厳密に従う JSON オブジェクトを **1つだけ** 出力し、\
        前置き・説明・コードフェンスのラベル等、余計なテキストを一切含めないでください。\n\
        JSON Schema:\n{}",
        serde_json::to_string(schema).unwrap_or_default()
    )
}
