//! Claude lewat SDK Rust resmi. Isi balasan disimpan utuh karena blok berpikir harus dikirim balik apa adanya.

use crate::{ModelError, Msg, Reply, Result, ToolCall, ToolDef, DEFAULT_MAX_TOKENS, TIMEOUT};
use anthropic::{
    types::beta::messages::{
        BetaFallbacksParam, BetaMessageParam, BetaStopReason, BetaTool, BetaToolInputSchema, MessageCreateParams,
    },
    ApiErrorKind, CallError, Client,
};
use serde_json::{json, Value};

/// Bila model menolak karena pengaman, server mencoba model cadangan sesuai kategorinya.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

#[derive(Clone)]
pub struct Claude {
    client: Client,
    model: String,
    max_tokens: i64,
}

fn convert(error: &CallError) -> ModelError {
    match error {
        CallError::Api(e) => match e.kind() {
            ApiErrorKind::Authentication | ApiErrorKind::PermissionDenied => ModelError::Unauthorized,
            ApiErrorKind::RateLimit => ModelError::RateLimited,
            _ => ModelError::Remote(e.to_string().chars().take(240).collect()),
        },
        other => ModelError::Unreachable(other.to_string().chars().take(240).collect()),
    }
}

/// Isi yang boleh dikirim balik: tanpa teks kosong, dan tanpa pikiran atau panggilan alat
/// dari model yang menolak sebelum blok `fallback`.
fn echoable(content: Vec<Value>) -> Vec<Value> {
    let cut = content.iter().rposition(|b| b["type"] == "fallback");
    content
        .into_iter()
        .enumerate()
        .filter(|(i, b)| {
            let refused =
                cut.is_some_and(|c| *i < c) && matches!(b["type"].as_str(), Some("thinking" | "redacted_thinking" | "tool_use"));
            !refused && !(b["type"] == "text" && b["text"].as_str().is_none_or(str::is_empty))
        })
        .map(|(_, b)| b)
        .collect()
}

fn to_wire(m: &Msg) -> Value {
    match m {
        Msg::User { text } => json!({"role": "user", "content": text}),
        Msg::Assistant { raw: Some(raw), .. } => json!({"role": "assistant", "content": raw}),
        Msg::Assistant { text, calls, .. } => {
            let mut blocks = Vec::new();
            if !text.is_empty() {
                blocks.push(json!({"type": "text", "text": text}));
            }
            blocks.extend(calls.iter().map(|c| json!({"type": "tool_use", "id": c.id, "name": c.name, "input": c.args})));
            json!({"role": "assistant", "content": blocks})
        }
        Msg::Tools { results } => {
            let blocks: Vec<Value> = results
                .iter()
                .map(|r| json!({"type": "tool_result", "tool_use_id": r.call_id, "content": r.content, "is_error": r.is_error}))
                .collect();
            json!({"role": "user", "content": blocks})
        }
    }
}

impl Claude {
    pub fn new(model: &str, key: String, base_url: Option<&str>, max_tokens: Option<i64>) -> Result<Self> {
        let mut builder = Client::builder().api_key(key).timeout(TIMEOUT);
        if let Some(url) = base_url {
            builder = builder.base_url(url);
        }
        let client = builder.build().map_err(|e| ModelError::Remote(e.to_string()))?;
        Ok(Self { client, model: model.into(), max_tokens: max_tokens.unwrap_or(DEFAULT_MAX_TOKENS) })
    }

    pub async fn chat(&self, system: &str, messages: &[Msg], tools: &[ToolDef]) -> Result<Reply> {
        let list: Vec<BetaMessageParam> = messages.iter().map(|m| BetaMessageParam::from_raw(to_wire(m))).collect();
        let mut params = MessageCreateParams::new(self.model.clone(), list, self.max_tokens)
            .system(system)
            .add_beta(FALLBACK_BETA)
            .fallbacks(BetaFallbacksParam::Default);
        for t in tools {
            let schema = BetaToolInputSchema::try_from(t.schema.clone())
                .map_err(|e| ModelError::Remote(format!("skema {}: {e}", t.name)))?;
            params = params.add_tool(BetaTool::new(t.name, schema).description(t.description));
        }
        let reply = self.client.beta().messages().create(params).await.map_err(|e| convert(&e))?;
        match &reply.stop_reason {
            Some(BetaStopReason::EndTurn | BetaStopReason::ToolUse | BetaStopReason::StopSequence) => {}
            Some(BetaStopReason::Refusal) => return Err(ModelError::Refused),
            _ => return Err(ModelError::CutOff),
        }
        let runs_tools = reply.stop_reason == Some(BetaStopReason::ToolUse);
        let (tokens_in, tokens_out) = (
            reply.usage.input_tokens
                + reply.usage.cache_read_input_tokens.unwrap_or(0)
                + reply.usage.cache_creation_input_tokens.unwrap_or(0),
            reply.usage.output_tokens,
        );
        let value = serde_json::to_value(&reply).map_err(|e| ModelError::Remote(e.to_string()))?;
        let content = echoable(value["content"].as_array().cloned().unwrap_or_default());
        let text =
            content.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n");
        let calls = content
            .iter()
            .filter(|b| runs_tools && b["type"] == "tool_use")
            .map(|b| ToolCall {
                id: b["id"].as_str().unwrap_or_default().into(),
                name: b["name"].as_str().unwrap_or_default().into(),
                args: b["input"].clone(),
            })
            .collect();
        Ok(Reply { message: Msg::Assistant { text, calls, raw: Some(Value::Array(content)) }, tokens_in, tokens_out })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refused_attempt_is_not_echoed() {
        let kept = echoable(vec![
            json!({"type": "thinking", "thinking": "", "signature": "a"}),
            json!({"type": "tool_use", "id": "1", "name": "x", "input": {}}),
            json!({"type": "fallback"}),
            json!({"type": "thinking", "thinking": "", "signature": "b"}),
            json!({"type": "text", "text": ""}),
            json!({"type": "tool_use", "id": "2", "name": "y", "input": {}}),
        ]);
        let kinds: Vec<_> = kept.iter().map(|b| (b["type"].as_str().unwrap(), b["id"].as_str())).collect();
        assert_eq!(kinds, [("fallback", None), ("thinking", None), ("tool_use", Some("2"))]);
    }

    /// Balasan tiruan dari server lokal: blok berpikir harus kembali persis sama di permintaan berikutnya.
    #[tokio::test]
    async fn tool_loop_round_trip() {
        let first = json!({
            "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-opus-5-6",
            "content": [
                {"type": "thinking", "thinking": "", "signature": "tanda-tangan"},
                {"type": "tool_use", "id": "toolu_1", "name": "get_workload", "input": {"unit": "Gudang"}}
            ],
            "stop_reason": "tool_use", "stop_sequence": null,
            "usage": {"input_tokens": 100, "output_tokens": 20}
        });
        let (url, seen) = crate::testing::serve(vec![(200, first)]).await;
        let claude = Claude::new("claude-opus-5-6", "kunci-uji".into(), Some(&url), Some(4096)).unwrap();
        let tools = [ToolDef {
            name: "get_workload",
            description: "Beban kerja",
            schema: json!({"type": "object", "properties": {"unit": {"type": "string"}}}),
        }];
        let reply = claude.chat("sistem", &[Msg::User { text: "Siapa longgar?".into() }], &tools).await.unwrap();
        let Msg::Assistant { calls, raw, .. } = &reply.message else { panic!() };
        assert_eq!(calls[0].args, json!({"unit": "Gudang"}));
        assert_eq!((reply.tokens_in, reply.tokens_out), (100, 20));
        assert_eq!(to_wire(&reply.message)["content"], *raw.as_ref().unwrap());
        assert_eq!(raw.as_ref().unwrap()[0]["signature"], "tanda-tangan");

        let sent = seen.lock().unwrap().remove(0);
        assert_eq!(sent["max_tokens"], 4096);
        assert_eq!(sent["fallbacks"], "default");
        assert_eq!(sent["tools"][0]["name"], "get_workload");
        assert_eq!(sent["messages"][0]["content"], "Siapa longgar?");
    }

    #[tokio::test]
    async fn bad_key_is_reported_clearly() {
        let body = json!({"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}});
        let (url, _) = crate::testing::serve(vec![(401, body)]).await;
        let claude = Claude::new("claude-opus-5-6", "salah".into(), Some(&url), None).unwrap();
        let e = claude.chat("s", &[Msg::User { text: "x".into() }], &[]).await.unwrap_err();
        assert!(matches!(e, ModelError::Unauthorized), "{e:?}");
    }
}
