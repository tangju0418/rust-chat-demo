#![allow(dead_code)]

use std::time::Duration;

use reqwest::header::{ACCEPT, CONNECTION, CONTENT_TYPE, HOST, USER_AGENT};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

const DEFAULT_MODEL: &str = "gpt-4o-mini";
const DEFAULT_API_BASE: &str = "http://openai-proxy.brain.loocaa.com";
const DEFAULT_TIMEOUT_SEC: u64 = 120;

#[derive(Debug, Clone, Serialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: content.into(),
        }
    }

    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".into(),
            content: content.into(),
        }
    }
}

#[derive(Debug, Serialize)]
struct ChatCompletionRequest<'a> {
    model: &'a str,
    messages: &'a [ChatMessage],
    stream: bool,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionResponse {
    choices: Vec<Choice>,
}

#[derive(Debug, Deserialize)]
struct Choice {
    message: MessageBody,
}

#[derive(Debug, Deserialize)]
struct MessageBody {
    content: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LlmConfig {
    pub api_base: String,
    pub api_key: Option<String>,
    pub timeout: Duration,
    pub model: String,
}

impl LlmConfig {
    pub fn from_env() -> Self {
        let api_base = std::env::var("LLM_API_BASE").unwrap_or_else(|_| DEFAULT_API_BASE.to_string());
        let api_key = std::env::var("LLM_API_KEY").ok().filter(|s| !s.trim().is_empty());
        let timeout_sec = std::env::var("LLM_TIMEOUT_SEC")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_TIMEOUT_SEC);
        let model = std::env::var("LLM_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.to_string());
        Self {
            api_base,
            api_key,
            timeout: Duration::from_secs(timeout_sec),
            model,
        }
    }

    pub fn use_mock(&self) -> bool {
        self.api_key.is_none()
    }
}

#[derive(Debug, Clone)]
pub struct LlmClient {
    http: reqwest::Client,
    config: LlmConfig,
}

impl LlmClient {
    pub fn new(config: LlmConfig) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .build()?;
        Ok(Self { http, config })
    }

    pub fn from_env() -> Result<Self, reqwest::Error> {
        Self::new(LlmConfig::from_env())
    }

    pub fn config(&self) -> &LlmConfig {
        &self.config
    }

    pub async fn forward_chat_completion(&self, body: Value) -> Result<Value, LlmError> {
        if self.config.use_mock() {
            return Ok(mock_chat_completion_response(&body, &self.config.model));
        }
        let key = self.config.api_key.as_deref().ok_or(LlmError::MissingApiKey)?;
        let base = self.config.api_base.trim_end_matches('/');
        let url = format!("{base}/v1/chat/completions");
        let host = reqwest::Url::parse(&url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| "openai-proxy.brain.loocaa.com".to_string());
        let res = self
            .http
            .post(&url)
            .header(ACCEPT, "application/json")
            .header(USER_AGENT, "Apifox/1.0.0 (https://apifox.com)")
            .header(CONTENT_TYPE, "application/json")
            .header(HOST, host)
            .header(CONNECTION, "keep-alive")
            .bearer_auth(key)
            .json(&body)
            .send()
            .await?;
        let status = res.status();
        let bytes = res.bytes().await?;
        if !status.is_success() {
            let body = String::from_utf8_lossy(&bytes).into_owned();
            return Err(LlmError::Upstream {
                status,
                body: body.chars().take(512).collect(),
            });
        }
        serde_json::from_slice(&bytes).map_err(|e| {
            LlmError::BadResponse(format!(
                "json: {e}, body: {}",
                String::from_utf8_lossy(&bytes)
                    .chars()
                    .take(200)
                    .collect::<String>()
            ))
        })
    }

    pub async fn chat_completion(&self, messages: Vec<ChatMessage>) -> Result<String, LlmError> {
        let body = serde_json::to_value(ChatCompletionRequest {
            model: self.config.model.as_str(),
            messages: &messages,
            stream: false,
        })
        .map_err(|e| LlmError::BadResponse(format!("serialize request: {e}")))?;
        let raw = self.forward_chat_completion(body).await?;
        let parsed: ChatCompletionResponse = serde_json::from_value(raw).map_err(|e| {
            LlmError::BadResponse(format!("json: {e}"))
        })?;
        let content = parsed
            .choices
            .first()
            .and_then(|c| c.message.content.clone())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| LlmError::BadResponse("missing choices[0].message.content".into()))?;
        Ok(content)
    }
}

fn mock_chat_completion_response(body: &Value, model: &str) -> Value {
    let prompt = body
        .get("messages")
        .and_then(|v| v.as_array())
        .and_then(|v| v.last())
        .and_then(|v| v.get("content"))
        .and_then(|v| v.as_str())
        .unwrap_or("hello");
    serde_json::json!({
        "id": "chatcmpl-mock",
        "object": "chat.completion",
        "created": 0,
        "model": model,
        "choices": [
            {
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": format!("[mock] response for: {prompt}"),
                    "refusal": null,
                    "annotations": []
                },
                "logprobs": null,
                "finish_reason": "stop"
            }
        ],
        "usage": {
            "prompt_tokens": 0,
            "completion_tokens": 0,
            "total_tokens": 0
        },
        "service_tier": "default",
        "system_fingerprint": "fp_mock"
    })
}

#[derive(Debug, Error)]
pub enum LlmError {
    #[error("LLM_API_KEY not set (use mock mode or set env)")]
    MissingApiKey,
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("upstream {status}: {body}")]
    Upstream {
        status: StatusCode,
        body: String,
    },
    #[error("bad response: {0}")]
    BadResponse(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mock_returns_fixed_reply_without_key() {
        let cfg = LlmConfig {
            api_base: DEFAULT_API_BASE.into(),
            api_key: None,
            timeout: Duration::from_secs(10),
            model: DEFAULT_MODEL.into(),
        };
        let client = LlmClient::new(cfg).expect("client");
        let out = client
            .chat_completion(vec![ChatMessage::user("hi")])
            .await
            .expect("ok");
        assert_eq!(out, "[mock] assistant reply");
    }
}
