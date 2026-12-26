//! Sambungan ke model AI: Ollama lokal, Claude, atau layanan lain yang mengikuti format OpenAI.
//!
//! Crate ini hanya mengirim pesan dan membaca balasan. Alat tidak pernah dijalankan di sini.

mod claude;
mod ollama;
mod openai;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(90);
pub const DEFAULT_MAX_TOKENS: i64 = 16_000;
pub const MIN_MAX_TOKENS: i64 = 256;
pub const MAX_MAX_TOKENS: i64 = 128_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub args: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolResult {
    pub call_id: String,
    pub name: String,
    pub content: String,
    pub is_error: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum Msg {
    User {
        text: String,
    },
    Assistant {
        text: String,
        calls: Vec<ToolCall>,
        /// Isi asli dari penyedia, dikirim balik apa adanya. Claude mensyaratkannya.
        #[serde(default)]
        raw: Option<Value>,
    },
    Tools {
        results: Vec<ToolResult>,
    },
}

#[derive(Debug, Clone)]
pub struct ToolDef {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub message: Msg,
    pub tokens_in: i64,
    pub tokens_out: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("Model AI belum diatur.")]
    NotConfigured,
    #[error("Tidak bisa menghubungi model AI. Periksa apakah layanannya berjalan. ({0})")]
    Unreachable(String),
    #[error("Kunci API ditolak. Periksa kembali kuncinya di Pengaturan.")]
    Unauthorized,
    #[error("Batas pemakaian model tercapai. Coba lagi beberapa saat lagi.")]
    RateLimited,
    #[error("Model menolak permintaan ini.")]
    Refused,
    #[error("Jawaban model terpotong sebelum selesai.")]
    CutOff,
    #[error("Model AI mengembalikan galat: {0}")]
    Remote(String),
    #[error("Alamat model tidak aman. Gunakan https, atau http untuk komputer ini saja.")]
    InsecureUrl,
    #[error("Batas max token harus antara {MIN_MAX_TOKENS} sampai {MAX_MAX_TOKENS}.")]
    InvalidMaxTokens,
}

pub type Result<T> = std::result::Result<T, ModelError>;

/// Pengaturan yang boleh disimpan di basis data. Kunci API disimpan terpisah di keyring.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModelConfig {
    /// Tanpa model: agen memakai rencana tetap dan templat.
    #[default]
    Off,
    Ollama {
        url: String,
        model: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_tokens: Option<i64>,
    },
    Claude {
        model: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_tokens: Option<i64>,
    },
    OpenaiCompatible {
        url: String,
        model: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_tokens: Option<i64>,
    },
}

impl ModelConfig {
    pub fn label(&self) -> String {
        match self {
            Self::Off => "Tanpa model".into(),
            Self::Ollama { model, .. } => format!("Ollama: {model}"),
            Self::Claude { model, .. } => format!("Claude: {model}"),
            Self::OpenaiCompatible { model, .. } => format!("Layanan lain: {model}"),
        }
    }

    pub fn max_tokens(&self) -> Option<i64> {
        match self {
            Self::Off => None,
            Self::Ollama { max_tokens, .. } | Self::Claude { max_tokens, .. } | Self::OpenaiCompatible { max_tokens, .. } => {
                *max_tokens
            }
        }
    }

    pub fn check_max_tokens(&self) -> Result<()> {
        match self.max_tokens() {
            Some(n) if !(MIN_MAX_TOKENS..=MAX_MAX_TOKENS).contains(&n) => Err(ModelError::InvalidMaxTokens),
            _ => Ok(()),
        }
    }

    pub fn needs_key(&self) -> bool {
        matches!(self, Self::Claude { .. } | Self::OpenaiCompatible { .. })
    }

    /// Apakah data keluar dari komputer ini.
    pub fn is_remote(&self) -> bool {
        match self {
            Self::Off => false,
            Self::Claude { .. } => true,
            Self::Ollama { url, .. } | Self::OpenaiCompatible { url, .. } => !is_loopback(url),
        }
    }
}

fn is_loopback(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))
}

/// http hanya boleh untuk komputer sendiri, supaya kunci dan data tidak lewat jaringan tanpa enkripsi.
fn check_url(url: &str) -> Result<()> {
    let secure = reqwest::Url::parse(url).is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some());
    if secure || (url.starts_with("http://") && is_loopback(url)) {
        Ok(())
    } else {
        Err(ModelError::InsecureUrl)
    }
}

#[derive(Clone)]
pub enum Model {
    Ollama(ollama::Ollama),
    Claude(claude::Claude),
    OpenAi(openai::OpenAi),
    /// Balasan yang sudah disiapkan, untuk pengujian agen.
    Scripted(std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<Reply>>>),
}

impl Model {
    pub fn connect(config: &ModelConfig, key: Option<String>) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .connect_timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| ModelError::Remote(e.to_string()))?;
        config.check_max_tokens()?;
        match config {
            ModelConfig::Off => Err(ModelError::NotConfigured),
            ModelConfig::Ollama { url, model, max_tokens } => {
                check_url(url)?;
                Ok(Self::Ollama(ollama::Ollama::new(http, url, model, *max_tokens)))
            }
            ModelConfig::Claude { model, max_tokens } => {
                Ok(Self::Claude(claude::Claude::new(model, key.ok_or(ModelError::Unauthorized)?, None, *max_tokens)?))
            }
            ModelConfig::OpenaiCompatible { url, model, max_tokens } => {
                check_url(url)?;
                Ok(Self::OpenAi(openai::OpenAi::new(http, url, model, key, *max_tokens)))
            }
        }
    }

    pub fn scripted(replies: impl IntoIterator<Item = Reply>) -> Self {
        Self::Scripted(std::sync::Arc::new(std::sync::Mutex::new(replies.into_iter().collect())))
    }

    pub async fn chat(&self, system: &str, messages: &[Msg], tools: &[ToolDef]) -> Result<Reply> {
        match self {
            Self::Ollama(m) => m.chat(system, messages, tools).await,
            Self::Claude(m) => m.chat(system, messages, tools).await,
            Self::OpenAi(m) => m.chat(system, messages, tools).await,
            Self::Scripted(q) => {
                let next = q.lock().map_err(|_| ModelError::Remote("antrean rusak".into()))?.pop_front();
                next.ok_or_else(|| ModelError::Remote("skenario habis".into()))
            }
        }
    }
}

/// Daftar model yang terpasang di Ollama.
pub async fn ollama_models(url: &str) -> Result<Vec<String>> {
    check_url(url)?;
    let http =
        reqwest::Client::builder().timeout(Duration::from_secs(4)).build().map_err(|e| ModelError::Remote(e.to_string()))?;
    let body = read(http.get(format!("{}/api/tags", url.trim_end_matches('/'))).send().await).await?;
    let names = body["models"].as_array().into_iter().flatten();
    Ok(names.filter_map(|m| m["name"].as_str().map(str::to_owned)).collect())
}

async fn read(sent: reqwest::Result<reqwest::Response>) -> Result<Value> {
    let response = sent.map_err(|e| ModelError::Unreachable(e.without_url().to_string()))?;
    let status = response.status();
    let text = response.text().await.map_err(|e| ModelError::Unreachable(e.without_url().to_string()))?;
    if status.is_success() {
        return serde_json::from_str(&text).map_err(|e| ModelError::Remote(format!("balasan bukan JSON: {e}")));
    }
    Err(match status.as_u16() {
        401 | 403 => ModelError::Unauthorized,
        429 => ModelError::RateLimited,
        code => {
            let body: Value = serde_json::from_str(&text).unwrap_or_default();
            let why = body["error"]["message"].as_str().or(body["error"].as_str()).unwrap_or("tanpa keterangan");
            ModelError::Remote(format!("{code}: {}", why.chars().take(200).collect::<String>()))
        }
    })
}

/// Server HTTP kecil untuk menguji format permintaan tanpa memanggil layanan sungguhan.
#[cfg(test)]
mod testing {
    use serde_json::Value;
    use std::sync::{Arc, Mutex};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    pub async fn serve(replies: Vec<(u16, Value)>) -> (String, Arc<Mutex<Vec<Value>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            for (status, reply) in replies {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut data = Vec::new();
                let mut buffer = [0u8; 8192];
                loop {
                    let n = socket.read(&mut buffer).await.unwrap();
                    data.extend_from_slice(&buffer[..n]);
                    let text = String::from_utf8_lossy(&data);
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let length: usize = head
                            .lines()
                            .find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|v| v.parse().unwrap()))
                            .unwrap_or(0);
                        if body.len() >= length {
                            log.lock().unwrap().push(serde_json::from_str(body).unwrap_or_default());
                            break;
                        }
                    }
                }
                let body = reply.to_string();
                let head = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                socket.write_all(head.as_bytes()).await.unwrap();
                socket.write_all(body.as_bytes()).await.unwrap();
            }
        });
        (url, seen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn history() -> Vec<Msg> {
        vec![
            Msg::User { text: "Halo".into() },
            Msg::Assistant {
                text: String::new(),
                calls: vec![ToolCall { id: "c1".into(), name: "t".into(), args: json!({"a": 1}) }],
                raw: None,
            },
            Msg::Tools {
                results: vec![ToolResult {
                    call_id: "c1".into(),
                    name: "t".into(),
                    content: "{\"b\":2}".into(),
                    is_error: false,
                }],
            },
        ]
    }

    #[tokio::test]
    async fn ollama_format() {
        let reply = json!({"message": {"role": "assistant", "content": "", "tool_calls": [{"function": {"name": "t", "arguments": {"a": 2}}}]}, "prompt_eval_count": 7, "eval_count": 3});
        let (url, seen) = testing::serve(vec![(200, reply)]).await;
        let m = Model::connect(&ModelConfig::Ollama { url, model: "qwen3:8b".into(), max_tokens: Some(4096) }, None).unwrap();
        let r = m.chat("s", &history(), &[]).await.unwrap();
        let Msg::Assistant { calls, .. } = r.message else { panic!() };
        assert_eq!((calls[0].name.as_str(), &calls[0].args), ("t", &json!({"a": 2})));
        let sent = seen.lock().unwrap().remove(0);
        assert_eq!(sent["stream"], false);
        assert_eq!(sent["options"]["num_predict"], 4096);
        assert_eq!(sent["messages"][3], json!({"role": "tool", "tool_name": "t", "content": "{\"b\":2}"}));
    }

    #[tokio::test]
    async fn openai_format() {
        let reply = json!({"choices": [{"finish_reason": "tool_calls", "message": {"content": null, "tool_calls": [{"id": "x", "function": {"name": "t", "arguments": "{\"a\":3}"}}]}}], "usage": {"prompt_tokens": 5, "completion_tokens": 2}});
        let (url, seen) = testing::serve(vec![(200, reply)]).await;
        let m =
            Model::connect(&ModelConfig::OpenaiCompatible { url, model: "m".into(), max_tokens: Some(2048) }, Some("k".into()))
                .unwrap();
        let r = m.chat("s", &history(), &[]).await.unwrap();
        let Msg::Assistant { calls, .. } = r.message else { panic!() };
        assert_eq!(calls[0].args, json!({"a": 3}));
        let sent = seen.lock().unwrap().remove(0);
        assert_eq!(sent["max_tokens"], 2048);
        assert_eq!(sent["messages"][2]["tool_calls"][0]["function"]["arguments"], "{\"a\":1}");
        assert_eq!(sent["messages"][3]["tool_call_id"], "c1");
    }

    #[tokio::test]
    async fn errors_are_explained() {
        let (url, _) = testing::serve(vec![(404, json!({"error": "model 'x' not found"}))]).await;
        let m = Model::connect(&ModelConfig::Ollama { url, model: "x".into(), max_tokens: None }, None).unwrap();
        assert!(m.chat("s", &history(), &[]).await.unwrap_err().to_string().contains("not found"));
        let off =
            Model::connect(&ModelConfig::Ollama { url: "http://127.0.0.1:9".into(), model: "x".into(), max_tokens: None }, None)
                .unwrap();
        assert!(matches!(off.chat("s", &history(), &[]).await, Err(ModelError::Unreachable(_))));
    }

    #[test]
    fn max_tokens_is_optional_and_bounded() {
        let old: ModelConfig = serde_json::from_value(json!({"kind": "claude", "model": "claude-opus-5-6"})).unwrap();
        assert_eq!(old.max_tokens(), None);
        let too_small = ModelConfig::Claude { model: "claude-opus-5-6".into(), max_tokens: Some(100) };
        let too_large = ModelConfig::Claude { model: "claude-opus-5-6".into(), max_tokens: Some(200_000) };
        assert!(matches!(too_small.check_max_tokens(), Err(ModelError::InvalidMaxTokens)));
        assert!(matches!(too_large.check_max_tokens(), Err(ModelError::InvalidMaxTokens)));
    }

    #[test]
    fn plain_http_is_only_for_this_computer() {
        for (url, ok) in [
            ("http://localhost:11434", true),
            ("http://127.0.0.1:1234/v1", true),
            ("https://api.contoh.id/v1", true),
            ("http://api.contoh.id/v1", false),
            ("http://localhost.contoh.id", false),
            ("ftp://localhost", false),
        ] {
            assert_eq!(check_url(url).is_ok(), ok, "{url}");
        }
    }
}
