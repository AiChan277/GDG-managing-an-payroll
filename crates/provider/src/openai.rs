use crate::{read, ModelError, Msg, Reply, Result, ToolCall, ToolDef};
use serde_json::{json, Value};

#[derive(Clone)]
pub struct OpenAi {
    http: reqwest::Client,
    url: String,
    model: String,
    key: Option<String>,
    max_tokens: Option<i64>,
}

impl OpenAi {
    pub fn new(http: reqwest::Client, url: &str, model: &str, key: Option<String>, max_tokens: Option<i64>) -> Self {
        Self { http, url: url.trim_end_matches('/').into(), model: model.into(), key, max_tokens }
    }

    pub async fn chat(&self, system: &str, messages: &[Msg], tools: &[ToolDef]) -> Result<Reply> {
        let mut list = vec![json!({"role": "system", "content": system})];
        for m in messages {
            match m {
                Msg::User { text } => list.push(json!({"role": "user", "content": text})),
                Msg::Assistant { text, calls, .. } => {
                    let mut item = json!({"role": "assistant", "content": text});
                    if !calls.is_empty() {
                        item["tool_calls"] = calls
                            .iter()
                            .map(|c| json!({"id": c.id, "type": "function", "function": {"name": c.name, "arguments": c.args.to_string()}}))
                            .collect();
                    }
                    list.push(item);
                }
                Msg::Tools { results } => {
                    for r in results {
                        list.push(json!({"role": "tool", "tool_call_id": r.call_id, "content": r.content}));
                    }
                }
            }
        }
        let tools: Vec<Value> = tools
            .iter()
            .map(|t| json!({"type": "function", "function": {"name": t.name, "description": t.description, "parameters": t.schema}}))
            .collect();
        let mut body = json!({"model": self.model, "messages": list, "tools": tools});
        if let Some(n) = self.max_tokens {
            body["max_tokens"] = json!(n);
        }
        let mut request = self.http.post(format!("{}/chat/completions", self.url)).json(&body);
        if let Some(key) = &self.key {
            request = request.bearer_auth(key);
        }
        let r = read(request.send().await).await?;
        let choice = &r["choices"][0];
        match choice["finish_reason"].as_str() {
            Some("length") => return Err(ModelError::CutOff),
            Some("content_filter") => return Err(ModelError::Refused),
            _ => {}
        }
        let message = &choice["message"];
        let calls = message["tool_calls"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| ToolCall {
                id: c["id"].as_str().unwrap_or_default().into(),
                name: c["function"]["name"].as_str().unwrap_or_default().into(),
                // Argumen yang bukan JSON diteruskan sebagai null supaya ditolak oleh pemeriksa alat.
                args: c["function"]["arguments"].as_str().and_then(|a| serde_json::from_str(a).ok()).unwrap_or_default(),
            })
            .collect();
        Ok(Reply {
            message: Msg::Assistant { text: message["content"].as_str().unwrap_or_default().into(), calls, raw: None },
            tokens_in: r["usage"]["prompt_tokens"].as_i64().unwrap_or(0),
            tokens_out: r["usage"]["completion_tokens"].as_i64().unwrap_or(0),
        })
    }
}
