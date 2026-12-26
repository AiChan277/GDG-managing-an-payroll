use crate::{read, Msg, Reply, Result, ToolCall, ToolDef};
use serde_json::{json, Value};

#[derive(Clone)]
pub struct Ollama {
    http: reqwest::Client,
    url: String,
    model: String,
    max_tokens: Option<i64>,
}

impl Ollama {
    pub fn new(http: reqwest::Client, url: &str, model: &str, max_tokens: Option<i64>) -> Self {
        Self { http, url: url.trim_end_matches('/').into(), model: model.into(), max_tokens }
    }

    pub async fn chat(&self, system: &str, messages: &[Msg], tools: &[ToolDef]) -> Result<Reply> {
        let mut list = vec![json!({"role": "system", "content": system})];
        for m in messages {
            match m {
                Msg::User { text } => list.push(json!({"role": "user", "content": text})),
                Msg::Assistant { text, calls, .. } => {
                    let calls: Vec<Value> =
                        calls.iter().map(|c| json!({"function": {"name": c.name, "arguments": c.args}})).collect();
                    list.push(json!({"role": "assistant", "content": text, "tool_calls": calls}));
                }
                Msg::Tools { results } => {
                    for r in results {
                        list.push(json!({"role": "tool", "tool_name": r.name, "content": r.content}));
                    }
                }
            }
        }
        let tools: Vec<Value> = tools
            .iter()
            .map(|t| json!({"type": "function", "function": {"name": t.name, "description": t.description, "parameters": t.schema}}))
            .collect();
        // Konteks bawaan Ollama terlalu kecil untuk daftar alat dan hasil kueri.
        let mut options = json!({"num_ctx": 16384, "temperature": 0.2});
        if let Some(n) = self.max_tokens {
            options["num_predict"] = json!(n);
        }
        let body = json!({
            "model": self.model, "messages": list, "tools": tools, "stream": false,
            "options": options,
        });
        let r = read(self.http.post(format!("{}/api/chat", self.url)).json(&body).send().await).await?;
        let message = &r["message"];
        let calls = message["tool_calls"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(i, c)| ToolCall {
                id: c["id"].as_str().map_or_else(|| format!("panggilan-{i}"), str::to_owned),
                name: c["function"]["name"].as_str().unwrap_or_default().into(),
                args: c["function"]["arguments"].clone(),
            })
            .collect();
        Ok(Reply {
            message: Msg::Assistant { text: message["content"].as_str().unwrap_or_default().into(), calls, raw: None },
            tokens_in: r["prompt_eval_count"].as_i64().unwrap_or(0),
            tokens_out: r["eval_count"].as_i64().unwrap_or(0),
        })
    }
}
