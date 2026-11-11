// SPDX-License-Identifier: GPL-3.0-or-later
//! Client « compatible OpenAI » : `/v1/chat/completions` (flux SSE) et
//! `/v1/models`. Couvre LM Studio, llama.cpp, vLLM et les API distantes qui
//! parlent ce protocole. La cle API, si presente, part en en-tete `Authorization`
//! et n'est jamais journalisee.
use std::time::Instant;

use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::{api_url, http_err, net_err, read_sse, remote_model};
use crate::ipc::error::IpcError;
use crate::ipc::types::{ChatRole, ChatStartReq, ChatStats, ModelInfo};
use crate::ollama::client::ChatEnd;

const LABEL: &str = "le fournisseur OpenAI";

pub struct OpenAiClient {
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

fn role_str(r: ChatRole) -> &'static str {
    match r {
        ChatRole::System => "system",
        ChatRole::User => "user",
        ChatRole::Assistant => "assistant",
    }
}

impl OpenAiClient {
    pub fn new(http: reqwest::Client, base_url: &str, api_key: Option<String>) -> Self {
        Self {
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
        }
    }

    fn auth(&self, rb: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.api_key {
            Some(k) if !k.is_empty() => rb.bearer_auth(k),
            _ => rb,
        }
    }

    pub async fn list_models(
        &self,
        cancel: &CancellationToken,
    ) -> Result<Vec<ModelInfo>, IpcError> {
        let url = api_url(&self.base_url, "models");
        let req = self.auth(self.http.get(&url)).send();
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
        let url = api_url(&self.base_url, "chat/completions");
        let messages: Vec<_> = req
            .messages
            .iter()
            .map(|m| json!({ "role": role_str(m.role), "content": m.content }))
            .collect();
        let mut body = json!({
            "model": req.model,
            "stream": true,
            "stream_options": { "include_usage": true },
            "messages": messages,
            "temperature": req.options.temperature,
        });
        if let Some(p) = req.options.top_p {
            body["top_p"] = json!(p);
        }
        if let Some(n) = req.options.num_predict.filter(|n| *n > 0) {
            body["max_tokens"] = json!(n);
        }
        if let Some(s) = req.options.seed {
            body["seed"] = json!(s);
        }
        if let Some(stop) = req.options.stop.as_ref().filter(|s| !s.is_empty()) {
            body["stop"] = json!(stop);
        }
        if req.format.is_some() {
            // Un format JSON demande : on signale « objet JSON » au fournisseur.
            body["response_format"] = json!({ "type": "json_object" });
        }

        let started = Instant::now();
        let send = self.auth(self.http.post(&url).json(&body)).send();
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

        let r = read_sse(resp, LABEL, cancel, |payload| {
            if payload == "[DONE]" {
                return std::ops::ControlFlow::Break(());
            }
            let v: serde_json::Value = match serde_json::from_str(payload) {
                Ok(v) => v,
                Err(_) => return std::ops::ControlFlow::Continue(()),
            };
            if let Some(c) = v["choices"][0]["delta"]["content"]
                .as_str()
                .filter(|c| !c.is_empty())
            {
                if first_token_ms.is_none() {
                    first_token_ms = Some(started.elapsed().as_millis() as u64);
                }
                on_delta(c, None);
            }
            if let Some(fr) = v["choices"][0]["finish_reason"].as_str() {
                done_reason = Some(fr.to_string());
            }
            if let Some(u) = v.get("usage").filter(|u| !u.is_null()) {
                prompt_tokens = u["prompt_tokens"].as_u64().unwrap_or(prompt_tokens);
                eval_tokens = u["completion_tokens"].as_u64().unwrap_or(eval_tokens);
            }
            std::ops::ControlFlow::Continue(())
        })
        .await;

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
