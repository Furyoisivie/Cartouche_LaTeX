// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes 54 à 60 : Ollama et chat en flux.

use std::sync::Arc;

use tauri::AppHandle;
use tauri::ipc::Channel;

use super::St;
use crate::ipc::error::R;
use crate::ipc::types::*;
use crate::ollama::ChatSink;

struct ChannelSink(Channel<ChatStreamEvent>);
impl ChatSink for ChannelSink {
    fn send(&self, ev: ChatStreamEvent) {
        let _ = self.0.send(ev);
    }
}

#[tauri::command]
pub async fn ollama_status(st: St<'_>, req: OllamaStatusReq) -> R<OllamaStatus> {
    if req.probe {
        Ok(st.ollama.probe().await)
    } else {
        Ok(st.ollama.current())
    }
}

#[tauri::command]
pub async fn ollama_start_server(_app: AppHandle, st: St<'_>) -> R<OllamaStatus> {
    match st.ollama.start_server().await {
        Ok(s) => Ok(s),
        Err(e) => {
            if e.code == crate::ipc::error::ErrorCode::Timeout {
                st.notify.simple(
                    NotificationLevel::Error,
                    NotificationSource::Ollama,
                    "Ollama n'a pas démarré.",
                    e.details
                        .as_ref()
                        .and_then(|d| d["log"].as_str().map(|l| format!("Journal : {l}"))),
                );
                return Ok(st.ollama.current());
            }
            Err(e)
        }
    }
}

#[tauri::command]
pub async fn ollama_list_models(st: St<'_>) -> R<Vec<ModelInfo>> {
    st.ollama.list_models().await
}

#[tauri::command]
pub async fn ollama_pull(_app: AppHandle, st: St<'_>, req: OllamaPullReq) -> R<PullIdRes> {
    Ok(PullIdRes {
        pull_id: st.ollama.pull(&req.model).await?,
    })
}

#[tauri::command]
pub async fn ollama_pull_cancel(st: St<'_>, req: PullIdReq) -> R<()> {
    st.ollama.pull_cancel(&req.pull_id)
}

#[tauri::command]
pub async fn ai_chat_start(
    st: St<'_>,
    req: ChatStartReq,
    on_event: Channel<ChatStreamEvent>,
) -> R<RequestIdRes> {
    let keep = st
        .setting_str("ai.keepAlive")
        .unwrap_or_else(|| "10m".into());
    let sink = Arc::new(ChannelSink(on_event));
    // Absent ou « ollama » (Ollama intégré) => chemin local inchangé ; sinon routage distant.
    let remote = req
        .provider_id
        .as_deref()
        .filter(|p| !p.is_empty() && *p != "ollama")
        .map(str::to_string);
    let id = match remote {
        Some(pid) => st.providers.chat(&pid, req, keep, sink).await?,
        None => st.ollama.chat_start(req, keep, sink).await?,
    };
    Ok(RequestIdRes { request_id: id })
}

#[tauri::command]
pub async fn ai_chat_cancel(st: St<'_>, req: RequestIdReq) -> R<()> {
    // L'identifiant n'existe que dans une seule table ; annuler des deux côtés est sûr.
    st.ollama.chat_cancel(&req.request_id);
    st.providers.chat_cancel(&req.request_id);
    Ok(())
}
