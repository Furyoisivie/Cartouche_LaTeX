// SPDX-License-Identifier: GPL-3.0-or-later
//! Connecteur Anthropic (API Messages) : `/v1/messages` en flux SSE et
//! `/v1/models`. Les messages « system » sont hisses dans le parametre `system`.
//! La cle API part en en-tete `x-api-key` et n'est jamais journalisee.
use std::time::Instant;

use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::{api_url, http_err, net_err, read_sse, remote_model};
use crate::ipc::error::IpcError;
use crate::ipc::types::{ChatRole, ChatStartReq, ChatStats, ModelInfo};
use crate::ollama::client::ChatEnd;

const LABEL: &str = "Anthropic";
const VERSION: &str = "2023-06-01";
const DEFAULT_MAX_TOKENS: i64 = 4096;

pub struct AnthropicClient {
    http: reqwest::Client,
    base_url: String,
    api_key: Option<String>,
}

#[derive(Deserialize)]
struct ModelsResp {
    data: Vec<ModelEntry>,
}
#[derive(Deserialize)]
struct ModelEntry {
    id: String,
}

impl AnthropicClient {
    pub fn new(http: reqwest::Client, base_url: &str, api_key: Option<String>) -> Self {
        Self {
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
        }
    }

    fn headers(&self, rb: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let rb = rb.header("anthropic-version", VERSION);
        match &self.api_key {
            Some(k) if !k.is_empty() => rb.header("x-api-key", k),
            _ => rb,
        }
    }

    pub async fn list_models(
        &self,
        cancel: &CancellationToken,
    ) -> Result<Vec<ModelInfo>, IpcError> {
        let url = api_url(&self.base_url, "models");
        let req = self.headers(self.http.get(&url)).send();
        let resp = tokio::select! {
            _ = cancel.cancelled() => return Err(IpcError::cancelled()),
            r = req => r.map_err(|e| net_err(LABEL, e))?,
        };
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(http_err(LABEL, status.as_u16(), &body));
        }
        let parsed: ModelsResp = resp.json().await.map_err(|e| net_err(LABEL, e))?;
        Ok(parsed
            .data
            .into_iter()
            .map(|m| remote_model(m.id))
            .collect())
    }

    pub async fn chat_stream(
        &self,
        req: &ChatStartReq,
        cancel: &CancellationToken,
        mut on_delta: impl FnMut(&str, Option<&str>) + Send,
    ) -> ChatEnd {
        let url = api_url(&self.base_url, "messages");

        // « system » hisse au niveau racine ; messages user/assistant uniquement.
        let mut system = String::new();
        let mut messages = Vec::new();
        for m in &req.messages {
            match m.role {
                ChatRole::System => {
                    if !system.is_empty() {
                        system.push_str("\n\n");
                    }
                    system.push_str(&m.content);
                }
                ChatRole::User => messages.push(json!({ "role": "user", "content": m.content })),
                ChatRole::Assistant => {
                    messages.push(json!({ "role": "assistant", "content": m.content }))
                }
            }
        }
        let max_tokens = match req.options.num_predict {
            Some(n) if n > 0 => n,
            _ => DEFAULT_MAX_TOKENS,
        };
        let mut body = json!({
            "model": req.model,
            "max_tokens": max_tokens,
            "stream": true,
            "messages": messages,
            "temperature": req.options.temperature,
        });
        if !system.is_empty() {
            body["system"] = json!(system);
        }
        if let Some(p) = req.options.top_p {
            body["top_p"] = json!(p);
        }
        if let Some(stop) = req.options.stop.as_ref().filter(|s| !s.is_empty()) {
            body["stop_sequences"] = json!(stop);
        }

        let started = Instant::now();
        let send = self.headers(self.http.post(&url).json(&body)).send();
        let resp = tokio::select! {
            _ = cancel.cancelled() => return ChatEnd::Error(IpcError::cancelled()),
            r = send => match r {
                Ok(r) => r,
                Err(e) => return ChatEnd::Error(net_err(LABEL, e)),
            },
        };
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return ChatEnd::Error(http_err(LABEL, status.as_u16(), &body));
        }

        let mut first_token_ms: Option<u64> = None;
        let mut prompt_tokens = 0u64;
        let mut eval_tokens = 0u64;
        let mut done_reason: Option<String> = None;
        let mut stream_error: Option<IpcError> = None;

        let r = read_sse(resp, LABEL, cancel, |payload| {
            let v: serde_json::Value = match serde_json::from_str(payload) {
                Ok(v) => v,
                Err(_) => return std::ops::ControlFlow::Continue(()),
            };
            match v["type"].as_str() {
                Some("content_block_delta") => {
                    let d = &v["delta"];
                    match d["type"].as_str() {
                        Some("text_delta") => {
                            if let Some(t) = d["text"].as_str().filter(|t| !t.is_empty()) {
                                if first_token_ms.is_none() {
                                    first_token_ms = Some(started.elapsed().as_millis() as u64);
                                }
                                on_delta(t, None);
                            }
                        }
                        Some("thinking_delta") => {
                            if let Some(t) = d["thinking"].as_str().filter(|t| !t.is_empty()) {
                                on_delta("", Some(t));
                            }
                        }
                        _ => {}
                    }
                }
                Some("message_start") => {
                    prompt_tokens = v["message"]["usage"]["input_tokens"]
                        .as_u64()
                        .unwrap_or(prompt_tokens);
                }
                Some("message_delta") => {
                    if let Some(r) = v["delta"]["stop_reason"].as_str() {
                        done_reason = Some(r.to_string());
                    }
                    eval_tokens = v["usage"]["output_tokens"].as_u64().unwrap_or(eval_tokens);
                }
                Some("error") => {
                    let msg = v["error"]["message"].as_str().unwrap_or("erreur du flux");
                    stream_error = Some(http_err(LABEL, 500, msg));
                    return std::ops::ControlFlow::Break(());
                }
                Some("message_stop") => return std::ops::ControlFlow::Break(()),
                _ => {}
            }
            std::ops::ControlFlow::Continue(())
        })
        .await;

        if let Some(e) = stream_error {
            return ChatEnd::Error(e);
        }
        if let Err(e) = r {
            return ChatEnd::Error(e);
        }
        let total_ms = started.elapsed().as_millis() as u64;
        let tps = if eval_tokens > 0 && total_ms > 0 {
            Some(eval_tokens as f64 / (total_ms as f64 / 1000.0))
        } else {
            None
        };
        ChatEnd::Done {
            stats: ChatStats {
                prompt_tokens,
                eval_tokens,
                load_ms: 0,
                prompt_eval_ms: 0,
                eval_ms: 0,
                total_ms,
                first_token_ms,
                tokens_per_second: tps,
            },
            done_reason,
        }
    }
}
