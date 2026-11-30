//! 道具の JSON Schema の**プロバイダ契約** (2026-12-01、外部レビュー「型を変えるたびに特定のプロバイダ
//! だけ 400 で落ちる。実 schema を全 adapter の encode に通し、禁止構文の混入を一括で検める契約テストを」)。
//!
//! 道具の schema は型から機械生成する (`emit_delta`) か手で書く (編集の道具・`emit_plan`) が、どちらも
//! **adapter の変換を通った後の形**がプロバイダに届く。変換表は通した形しか知らない (failures #113) ので、
//! ここは「各 adapter が実際に wire へ出す JSON」を取り出して、プロバイダごとの規則で検める:
//!
//! - **全経路**: 自己完結 (`$ref` / `$defs` / `definitions` / `$schema` が無い — Grok などの tool-call
//!   grammar は参照を解決せず、`ops` を縛れずに空デルタになった) / 根は `type: object` /
//!   `required` は `properties` にある名前だけ。
//! - **Gemini** (`functionDeclarations[].parameters` = OpenAPI 3.0 のサブセット): キーは Schema 型の欄だけ
//!   (知らないキーは `Unknown name` の 400 = #99 の `additionalProperties`) / `oneOf` は**黙って落とされ**
//!   制約が消える (#52) / `type` は単一の文字列 (配列は 400、#113)。
//! - **Anthropic の strict** (`ToolSpec.strict` の道具だけ。名指しの強制を断られて降格した周に送る):
//!   全 object に `additionalProperties: false` / 数値・文字列の範囲制約と複雑な配列制約は不可 /
//!   `format` は決まった一覧だけ / `oneOf` は対応の一覧に無い (`anyOf` / `allOf` は可)。
//!
//! 検査するのは**形の規則**で、相手が実際に受理するかは live でしか分からない (#99 の一般化)。
//! 規則の出所は実測した 400 (上の failures 番号) と各プロバイダの API リファレンス。

use serde_json::{Map, Value};

use crate::canonical::{ChatRequest, ToolChoice, ToolSpec};
use crate::config::ToolMode;
use crate::{anthropic, gemini, openai_compat, responses};

/// 道具の schema が届く wire の形。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wire {
    /// `tools[].function.parameters` (OpenAI / Grok / さくら / ローカル互換・Meta の互換口)。
    OpenAiCompat,
    /// `tools[].input_schema` (Anthropic ネイティブ)。
    Anthropic,
    /// Anthropic で名指しの強制を断られて降格した周の、`strict: true` つきの道具。
    AnthropicStrict,
    /// `tools[].functionDeclarations[].parameters` (`gemini::adapt_schema` を通った後)。
    Gemini,
    /// `tools[].parameters` (Responses 形 = Perplexity / Meta)。
    Responses,
}

impl Wire {
    pub fn label(self) -> &'static str {
        match self {
            Wire::OpenAiCompat => "openai_compat",
            Wire::Anthropic => "anthropic",
            Wire::AnthropicStrict => "anthropic_strict",
            Wire::Gemini => "gemini",
            Wire::Responses => "responses",
        }
    }
}

/// 規則に反した箇所 1 つ。`path` は schema の中の JSON Pointer。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub wire: Wire,
    pub path: String,
    pub message: String,
}

impl std::fmt::Display for Violation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = if self.path.is_empty() { "/" } else { self.path.as_str() };
        write!(f, "[{}] {path}: {}", self.wire.label(), self.message)
    }
}

/// 道具 1 本を全 adapter の encode に通し、各 wire に載った schema を返す。取り出すのは**シリアライズした
/// wire の JSON から** (adapter の構造体ではなく、実際に送るバイト列と同じもの)。strict の道具だけ
/// [`Wire::AnthropicStrict`] (降格した周の encode) も含む。
pub fn wire_schemas(tool: &ToolSpec) -> Vec<(Wire, Value)> {
    let req = ChatRequest {
        model: "contract".into(),
        messages: vec![crate::wire::ChatMessage::user("x")],
        tools: vec![tool.clone()],
        tool_choice: ToolChoice::Specific(tool.name.clone()),
        temperature: None,
        max_tokens: 1024,
        effort: None,
        cache_tail: false,
    };
    let json = |v: &dyn erased::Ser| v.to_value();
    let pick = |root: Value, pointer: &str| -> Value {
        root.pointer(pointer).cloned().unwrap_or_else(|| panic!("wire に {pointer} が無い: {root}"))
    };
    let mut out = vec![
        (
            Wire::OpenAiCompat,
            pick(json(&openai_compat::encode(&req, ToolMode::Forced)), "/tools/0/function/parameters"),
        ),
        (Wire::Anthropic, pick(json(&anthropic::encode_with(&req, true)), "/tools/0/input_schema")),
        (
            Wire::Gemini,
            pick(json(&gemini::encode(&req)), "/tools/0/functionDeclarations/0/parameters"),
        ),
        (
            Wire::Responses,
            pick(json(&responses::encode(&req, responses::Flavor::OpenAi)), "/tools/0/parameters"),
        ),
    ];
    if tool.strict {
        let downgraded = json(&anthropic::encode_with(&req, false));
        assert_eq!(
            downgraded.pointer("/tools/0/strict"),
            Some(&Value::Bool(true)),
            "降格した周では strict の道具に strict: true が載る"
        );
        out.push((Wire::AnthropicStrict, pick(downgraded, "/tools/0/input_schema")));
    }
    out
}

/// 道具 1 本の契約違反を全 wire について集める (空なら通る)。
pub fn check_tool(tool: &ToolSpec) -> Vec<Violation> {
    wire_schemas(tool).into_iter().flat_map(|(wire, schema)| violations(wire, &schema)).collect()
}

/// wire に載った schema 1 つを、その wire の規則で検める。
pub fn violations(wire: Wire, schema: &Value) -> Vec<Violation> {
    let mut out = Vec::new();
    let mut bad = |path: &str, message: String| {
        out.push(Violation { wire, path: path.to_string(), message });
    };
    if schema.get("type").and_then(Value::as_str) != Some("object") {
        bad("", "根は `type: object` (道具の引数は object で渡す)".into());
    }
    visit(schema, "", &mut |node, path| check_node(wire, node, path, &mut bad));
    out
}

/// Gemini の `Schema` 型の欄 (functionDeclarations の parameters、v1beta の API リファレンス)。
const GEMINI_KEYS: &[&str] = &[
    "type",
    "format",
    "title",
    "description",
    "nullable",
    "enum",
    "maxItems",
    "minItems",
    "properties",
    "required",
    "minProperties",
    "maxProperties",
    "minLength",
    "maxLength",
    "pattern",
    "example",
    "anyOf",
    "propertyOrdering",
    "default",
    "items",
    "minimum",
    "maximum",
];

/// strict で使えない制約 (数値・文字列の範囲、複雑な配列制約)。
const STRICT_UNSUPPORTED: &[&str] = &[
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "multipleOf",
    "minLength",
    "maxLength",
    "maxItems",
    "uniqueItems",
    "contains",
    "minContains",
    "maxContains",
    "oneOf",
];

/// strict で使える文字列の `format`。
const STRICT_FORMATS: &[&str] =
    &["date-time", "time", "date", "duration", "email", "hostname", "uri", "ipv4", "ipv6", "uuid"];

fn check_node(wire: Wire, node: &Map<String, Value>, path: &str, bad: &mut dyn FnMut(&str, String)) {
    // 全経路: 自己完結と required の整合。
    for k in ["$ref", "$defs", "definitions", "$schema"] {
        if node.contains_key(k) {
            bad(path, format!("`{k}` がある (参照を解決しない grammar では制約が消える — inline_schema_defs で自己完結に)"));
        }
    }
    if let Some(Value::Array(required)) = node.get("required") {
        let props = node.get("properties").and_then(Value::as_object);
        for r in required {
            let name = r.as_str().unwrap_or_default();
            if !props.is_some_and(|p| p.contains_key(name)) {
                bad(path, format!("required の `{name}` が properties に無い"));
            }
        }
    }
    match wire {
        Wire::Gemini => {
            for k in node.keys() {
                match k.as_str() {
                    "oneOf" => bad(path, "`oneOf` は Gemini に黙って落とされ制約が消える (#52 — anyOf に付け替える)".into()),
                    "additionalProperties" => {
                        bad(path, "`additionalProperties` は Gemini で `Unknown name` の 400 (#99)".into())
                    }
                    k if !GEMINI_KEYS.contains(&k) => {
                        bad(path, format!("`{k}` は Gemini の Schema に無い欄 (`Unknown name` の 400 になる — adapt_schema で畳むか外す)"))
                    }
                    _ => {}
                }
            }
            if let Some(t) = node.get("type") {
                if !t.is_string() {
                    bad(path, format!("`type` が単一の文字列でない ({t}) — Gemini は配列で 400 (#113、nullable に畳む)"));
                }
            }
        }
        Wire::AnthropicStrict => {
            let is_object = node.get("type").and_then(Value::as_str) == Some("object") || node.contains_key("properties");
            if is_object && node.get("additionalProperties") != Some(&Value::Bool(false)) {
                bad(path, "strict では全 object に `additionalProperties: false` が要る".into());
            }
            for k in STRICT_UNSUPPORTED {
                if node.contains_key(*k) {
                    bad(path, format!("`{k}` は strict で使えない"));
                }
            }
            if let Some(n) = node.get("minItems").and_then(Value::as_u64) {
                if n > 1 {
                    bad(path, format!("`minItems: {n}` は strict で使えない (0 か 1 だけ)"));
                }
            }
            if let Some(f) = node.get("format").and_then(Value::as_str) {
                if !STRICT_FORMATS.contains(&f) {
                    bad(path, format!("`format: {f}` は strict の対応一覧に無い"));
                }
            }
        }
        Wire::OpenAiCompat | Wire::Anthropic | Wire::Responses => {}
    }
}

/// schema の節点 (object) を全部たどる。たどるのは schema を値に持つ欄だけ — `properties` (名前 → schema) /
/// `items` / `anyOf` `oneOf` `allOf` / `not` / `additionalProperties` (schema のとき) / `$defs` `definitions`。
/// `enum` `default` `example` などの値は schema ではないので入らない (中の名前を欄と取り違えない)。
fn visit(value: &Value, path: &str, f: &mut dyn FnMut(&Map<String, Value>, &str)) {
    let Some(node) = value.as_object() else { return };
    f(node, path);
    for (k, v) in node {
        let here = format!("{path}/{}", k.replace('~', "~0").replace('/', "~1"));
        match k.as_str() {
            "properties" | "$defs" | "definitions" | "patternProperties" => {
                if let Some(m) = v.as_object() {
                    for (name, sub) in m {
                        visit(sub, &format!("{here}/{}", name.replace('~', "~0").replace('/', "~1")), f);
                    }
                }
            }
            "items" | "not" | "additionalProperties" => match v {
                Value::Array(a) => a.iter().enumerate().for_each(|(i, s)| visit(s, &format!("{here}/{i}"), f)),
                other => visit(other, &here, f),
            },
            "anyOf" | "oneOf" | "allOf" | "prefixItems" => {
                if let Some(a) = v.as_array() {
                    a.iter().enumerate().for_each(|(i, s)| visit(s, &format!("{here}/{i}"), f));
                }
            }
            _ => {}
        }
    }
}

/// adapter ごとに型の違う wire 構造体を同じ形 (JSON) で取り出すための小さな包み。
mod erased {
    pub trait Ser {
        fn to_value(&self) -> serde_json::Value;
    }
    impl<T: serde::Serialize> Ser for T {
        fn to_value(&self) -> serde_json::Value {
            serde_json::to_value(self).expect("wire の構造体は JSON にできる")
        }
    }
}

// =============================================================================
// PoC
// =============================================================================
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tool(parameters: Value, strict: bool) -> ToolSpec {
        ToolSpec { name: "t".into(), description: "d".into(), parameters, strict }
    }

    fn report(v: &[Violation]) -> String {
        v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("\n")
    }

    /// 【実 schema の契約】GM が毎ターン送る `emit_delta` (型から機械生成) が、どの adapter を通っても
    /// その wire の規則を破らない。判定様式で落とす op の組み合わせ (既定 = check_under を隠す /
    /// percentile = check を隠す / どちらも残す) を全部通す。**型に新しい形の欄を足した日に、Gemini だけ
    /// 400 で落ちる (#113) をここで先に鳴らす。**
    #[test]
    fn the_gm_schema_passes_every_wire_contract() {
        for banned in [&["check_under"][..], &["check"][..], &[][..]] {
            let t = tool(crate::state_delta_schema_excluding(banned), false);
            let v = check_tool(&t);
            assert!(v.is_empty(), "emit_delta (除外 {banned:?}) が契約に反する:\n{}", report(&v));
            // 各 wire に実際に載っている (取り出しが空振りしていない)。
            let wires: Vec<Wire> = wire_schemas(&t).into_iter().map(|(w, _)| w).collect();
            assert_eq!(wires, [Wire::OpenAiCompat, Wire::Anthropic, Wire::Gemini, Wire::Responses]);
        }
        // 検査が中まで届いている: Gemini の wire で ops の各 op の欄と、台詞の段の話者 (Option = #113 の形)
        // までたどる。
        let t = tool(crate::state_delta_schema(), false);
        let (_, gemini) = wire_schemas(&t).into_iter().find(|(w, _)| *w == Wire::Gemini).unwrap();
        let mut paths = Vec::new();
        visit(&gemini, "", &mut |_, p| paths.push(p.to_string()));
        assert!(paths.iter().any(|p| p == "/properties/ops/items/anyOf/0/properties/op"), "{paths:?}");
        assert!(paths.iter().any(|p| p.ends_with("/properties/speaker")), "{paths:?}");
        let variants = t.parameters.pointer("/properties/ops/items/oneOf").and_then(Value::as_array).unwrap().len();
        let visited = paths.iter().filter(|p| {
            p.strip_prefix("/properties/ops/items/anyOf/").is_some_and(|rest| rest.parse::<usize>().is_ok())
        });
        assert_eq!(visited.count(), variants, "op の枝を全部たどる");
    }

    /// 【検査は adapter を通った後の形に掛かる】素の schema に Gemini の嫌う形 (oneOf・型の配列・
    /// additionalProperties) があっても、adapter が畳むので契約は通る。**adapter が知らない形** (`const` など)
    /// は Gemini の wire にそのまま出て、契約が鳴る (= 変換表に腕を足すか、その形を schema に入れない)。
    #[test]
    fn the_contract_checks_what_each_adapter_actually_sends() {
        let known = tool(
            json!({
                "type": "object",
                "properties": {
                    "a": { "oneOf": [{ "type": "string" }, { "type": "integer" }] },
                    "b": { "type": ["string", "null"] },
                    "c": { "type": "object", "properties": {}, "additionalProperties": false }
                },
                "required": ["a"],
                "additionalProperties": false
            }),
            false,
        );
        let v = check_tool(&known);
        assert!(v.is_empty(), "adapter が畳む形は通る:\n{}", report(&v));

        let unknown = tool(json!({ "type": "object", "properties": { "op": { "const": "move" } } }), false);
        let v = check_tool(&unknown);
        assert_eq!(v.len(), 1, "{}", report(&v));
        assert_eq!((v[0].wire, v[0].path.as_str()), (Wire::Gemini, "/properties/op"));
        assert!(v[0].message.contains("`const`"), "{}", v[0]);
    }

    /// 【規則ごとに、実測した失敗の形を鳴らす】wire に載った後の schema を直に渡す (adapter が退行した想定)。
    #[test]
    fn each_rule_names_the_measured_failure() {
        let only = |wire: Wire, schema: Value| -> Vec<String> {
            violations(wire, &schema).into_iter().map(|v| format!("{} {}", v.path, v.message)).collect()
        };
        // Gemini: 型の配列 (#113) / oneOf (#52) / additionalProperties (#99)。
        let g = only(Wire::Gemini, json!({ "type": "object", "properties": { "s": { "type": ["string", "null"] } } }));
        assert!(g.len() == 1 && g[0].starts_with("/properties/s ") && g[0].contains("#113"), "{g:?}");
        let g = only(Wire::Gemini, json!({ "type": "object", "properties": { "ops": { "type": "array", "items": { "oneOf": [] } } } }));
        assert!(g.len() == 1 && g[0].starts_with("/properties/ops/items ") && g[0].contains("#52"), "{g:?}");
        let g = only(Wire::Gemini, json!({ "type": "object", "properties": {}, "additionalProperties": false }));
        assert!(g.len() == 1 && g[0].contains("#99"), "{g:?}");
        // enum の値は schema ではない (中の名前を欄と取り違えない)。
        assert!(only(Wire::Gemini, json!({ "type": "object", "properties": { "op": { "type": "string", "enum": ["const", "$ref"] } } })).is_empty());

        // 全経路: 自己完結 / 根は object / required は properties の中だけ。
        for wire in [Wire::OpenAiCompat, Wire::Anthropic, Wire::Responses, Wire::Gemini] {
            let r = only(wire, json!({ "type": "object", "properties": { "x": { "$ref": "#/definitions/X" } } }));
            assert!(r.iter().any(|m| m.starts_with("/properties/x ") && m.contains("`$ref`")), "{wire:?} {r:?}");
            assert!(!only(wire, json!({ "type": "string" })).is_empty(), "{wire:?}: 根が object でない");
            let r = only(wire, json!({ "type": "object", "properties": { "path": { "type": "string" } }, "required": ["pth"] }));
            assert!(r.iter().any(|m| m.contains("`pth`")), "{wire:?} {r:?}");
        }

        // Anthropic の strict: 全 object に additionalProperties: false / 範囲制約なし / minItems は 0 か 1 /
        // format は一覧だけ。strict でない Anthropic には掛けない。
        let loose = json!({
            "type": "object",
            "properties": {
                "files": { "type": "array", "minItems": 2, "items": { "type": "object", "properties": { "n": { "type": "integer", "minimum": 0, "format": "uint32" } } } }
            },
            "additionalProperties": false
        });
        let s = only(Wire::AnthropicStrict, loose.clone());
        for want in ["/properties/files `minItems: 2`", "/properties/files/items strict では全 object", "/properties/files/items/properties/n `minimum`", "/properties/files/items/properties/n `format: uint32`"] {
            assert!(s.iter().any(|m| m.starts_with(want)), "{want} が無い: {s:?}");
        }
        assert!(only(Wire::Anthropic, loose).is_empty(), "strict でなければ掛けない");
    }

    /// 【strict の道具だけ降格した周の wire を検める】strict を名乗った道具は、強制が通る周と降格した周の
    /// 両方の wire に出る。strict の規則は降格した周 (strict: true が載る) にだけ掛かる。
    #[test]
    fn strict_tools_are_checked_on_the_downgraded_wire_too() {
        let ok = json!({
            "type": "object",
            "properties": { "files": { "type": "array", "items": { "type": "string" } } },
            "required": ["files"],
            "additionalProperties": false
        });
        let wires: Vec<Wire> = wire_schemas(&tool(ok.clone(), true)).into_iter().map(|(w, _)| w).collect();
        assert!(wires.contains(&Wire::AnthropicStrict));
        // ただし Gemini は additionalProperties を嫌う — adapter が剥がすので通る。
        assert!(check_tool(&tool(ok, true)).is_empty());
        let missing = json!({ "type": "object", "properties": { "files": { "type": "array", "items": { "type": "string" } } } });
        let v = check_tool(&tool(missing, true));
        assert!(v.iter().all(|x| x.wire == Wire::AnthropicStrict) && !v.is_empty(), "{}", report(&v));
    }
}
