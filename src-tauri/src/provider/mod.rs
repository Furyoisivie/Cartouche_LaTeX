// SPDX-License-Identifier: GPL-3.0-or-later
//! Abstraction « fournisseur de modeles » (Palier 1). Une interface commune
//! derriere laquelle vivent Ollama (local, deja gere par `crate::ollama`), un
//! endpoint compatible OpenAI (LM Studio, llama.cpp, vLLM, API distantes) et
//! l'API Messages d'Anthropic. Le but : ne pas dependre d'un fournisseur unique.
//!
//! Cette couche est additive. Le chat Ollama existant reste inchange ; seuls les
//! fournisseurs distants passent par ce module. Elle est branchee a l'IPC au
//! Palier 1b (commandes `provider_*` et routage de `ai_chat_start`).
#![allow(dead_code)]

pub mod anthropic;
pub mod manager;
pub mod openai;

pub use manager::ProviderManager;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::types::{ChatStartReq, ModelInfo};
use crate::ollama::client::ChatEnd;

/// Nature d'un fournisseur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderKind {
    /// Ollama local, gere par `crate::ollama` (present pour completude).
    Ollama,
    /// Endpoint parlant le protocole OpenAI (`/v1/chat/completions`).
    OpenaiCompat,
    /// API Messages d'Anthropic (`/v1/messages`).
    Anthropic,
}

/// Configuration d'un fournisseur, telle que persistee dans les reglages.
/// La cle API ne figure jamais ici : elle vit dans le trousseau de l'OS
/// (`crate::secrets`), indexee par `id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    pub id: String,
    pub kind: ProviderKind,
    pub label: String,
    pub base_url: String,
    pub enabled: bool,
    /// Modele par defaut propose dans l'interface, optionnel.
    #[serde(default)]
    pub default_model: Option<String>,
}

impl ProviderConfig {
    /// Un fournisseur est « distant » (envoi de donnees hors de la machine) s'il
    /// n'est pas Ollama et que son hote n'est pas la boucle locale. Sert au
    /// garde-fou d'egress (l'interface previent avant tout envoi distant).
    pub fn is_remote(&self) -> bool {
        if self.kind == ProviderKind::Ollama {
            return false;
        }
        !host_is_loopback(&self.base_url)
    }
}

fn host_is_loopback(url: &str) -> bool {
    // Analyse volontairement permissive : en cas de doute, considerer distant.
    let after_scheme = url.split("://").nth(1).unwrap_or(url);
    let host = after_scheme
        .split('/')
        .next()
        .unwrap_or("")
        .rsplit('@')
        .next()
        .unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]")
}

// Interface commune (documentee) : chaque client distant expose deux methodes
// `async` inherentes de meme signature, dispatchees par l'enum `RemoteClient` :
//   async fn list_models(&self, cancel: &CancellationToken) -> Result<Vec<ModelInfo>, IpcError>
//   async fn chat_stream(&self, req, cancel, on_delta: FnMut(&str, Option<&str>)) -> ChatEnd
// Le callback `on_delta(content, thinking)` reprend la convention du client Ollama.

/// Construit le client adapte a une configuration et a une cle API optionnelle.
/// Ollama n'est pas construit ici : il reste gere par `crate::ollama`.
pub enum RemoteClient {
    Openai(openai::OpenAiClient),
    Anthropic(anthropic::AnthropicClient),
}

impl RemoteClient {
    pub fn from_config(
        http: reqwest::Client,
        cfg: &ProviderConfig,
        api_key: Option<String>,
    ) -> Result<Self, IpcError> {
        match cfg.kind {
            ProviderKind::Ollama => Err(IpcError::new(
                ErrorCode::InvalidArgument,
                "Ollama est gere localement, pas comme client distant.",
            )),
            ProviderKind::OpenaiCompat => Ok(Self::Openai(openai::OpenAiClient::new(
                http,
                &cfg.base_url,
                api_key,
            ))),
            ProviderKind::Anthropic => Ok(Self::Anthropic(anthropic::AnthropicClient::new(
                http,
                &cfg.base_url,
                api_key,
            ))),
        }
    }

    pub async fn list_models(
        &self,
        cancel: &CancellationToken,
    ) -> Result<Vec<ModelInfo>, IpcError> {
        match self {
            Self::Openai(c) => c.list_models(cancel).await,
            Self::Anthropic(c) => c.list_models(cancel).await,
        }
    }

    pub async fn chat_stream(
        &self,
        req: &ChatStartReq,
        cancel: &CancellationToken,
        on_delta: impl FnMut(&str, Option<&str>) + Send,
    ) -> ChatEnd {
        match self {
            Self::Openai(c) => c.chat_stream(req, cancel, on_delta).await,
            Self::Anthropic(c) => c.chat_stream(req, cancel, on_delta).await,
        }
    }
}

/// Un modele distant minimal (nom seul connu) presente a l'interface.
pub(crate) fn remote_model(name: impl Into<String>) -> ModelInfo {
    ModelInfo {
        name: name.into(),
        digest: String::new(),
        size_bytes: 0,
        family: None,
        parameter_size: None,
        quantization: None,
        capabilities: vec!["completion".to_string()],
        roles: vec![crate::ipc::types::ModelRole::Chat],
        context_length: None,
        loaded: false,
        modified_at_ms: 0,
    }
}

/// Erreur reseau commune aux clients distants. Ne contient jamais la cle API.
pub(crate) fn net_err(label: &str, e: reqwest::Error) -> IpcError {
    if e.is_connect() || e.is_timeout() {
        IpcError::new(
            ErrorCode::Unavailable,
            format!("{label} ne repond pas (connexion ou delai)."),
        )
    } else {
        IpcError::new(ErrorCode::Network, format!("Erreur reseau avec {label}."))
    }
}

/// Lit un flux SSE (`text/event-stream`) et appelle `on_data` pour chaque ligne
/// `data:`. Honore l'annulation et decoupe les evenements sur la ligne vide, donc
/// un caractere multi-octets coupe entre deux paquets reseau est decode correctement
/// (le payload d'un evenement complet est toujours de l'UTF-8 valide).
pub(crate) async fn read_sse<F>(
    resp: reqwest::Response,
    label: &str,
    cancel: &CancellationToken,
    mut on_data: F,
) -> Result<(), IpcError>
where
    F: FnMut(&str) -> std::ops::ControlFlow<()> + Send,
{
    use futures_util::StreamExt;
    let mut stream = resp.bytes_stream();
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let chunk = tokio::select! {
            _ = cancel.cancelled() => return Err(IpcError::cancelled()),
            c = stream.next() => c,
        };
        match chunk {
            None => break,
            Some(Err(e)) => return Err(net_err(label, e)),
            Some(Ok(bytes)) => {
                buf.extend_from_slice(&bytes);
                while let Some((content_len, consumed)) = event_boundary(&buf) {
                    let event: Vec<u8> = buf.drain(..consumed).collect();
                    for line in event[..content_len].split(|&b| b == b'\n') {
                        let line = line.strip_suffix(b"\r").unwrap_or(line);
                        if let Some(rest) = line.strip_prefix(b"data:") {
                            let payload = String::from_utf8_lossy(rest).trim().to_string();
                            if let std::ops::ControlFlow::Break(()) = on_data(&payload) {
                                return Ok(());
                            }
                        }
                    }
                }
            }
        }
    }
    // Vide un dernier evenement sans ligne vide terminale.
    if !buf.is_empty() {
        for line in buf.split(|&b| b == b'\n') {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if let Some(rest) = line.strip_prefix(b"data:") {
                let payload = String::from_utf8_lossy(rest).trim().to_string();
                if let std::ops::ControlFlow::Break(()) = on_data(&payload) {
                    return Ok(());
                }
            }
        }
    }
    Ok(())
}

/// Position de la premiere ligne vide separant deux evenements SSE. Renvoie
/// `(longueur du contenu avant la ligne vide, octets consommes separateur compris)`.
fn event_boundary(buf: &[u8]) -> Option<(usize, usize)> {
    let mut i = 0;
    while i < buf.len() {
        if buf[i] == b'\n' {
            if buf.get(i + 1) == Some(&b'\n') {
                return Some((i, i + 2));
            }
            if buf.get(i + 1) == Some(&b'\r') && buf.get(i + 2) == Some(&b'\n') {
                return Some((i, i + 3));
            }
        }
        i += 1;
    }
    None
}

/// Construit une URL d'API en gerant un `base_url` qui inclut deja `/v1` ou non.
pub(crate) fn api_url(base: &str, path: &str) -> String {
    let b = base.trim_end_matches('/');
    if b.ends_with("/v1") {
        format!("{b}/{path}")
    } else {
        format!("{b}/v1/{path}")
    }
}

/// Erreur HTTP applicative (statut non 2xx). Le corps peut etre tronque et ne
/// doit pas etre renvoye tel quel s'il risque de contenir des secrets ; ici il
/// s'agit de messages d'erreur du fournisseur, repris de facon concise.
pub(crate) fn http_err(label: &str, status: u16, body: &str) -> IpcError {
    let code = match status {
        401 | 403 => ErrorCode::Restricted,
        404 => ErrorCode::ModelNotFound,
        408 | 504 => ErrorCode::Timeout,
        _ => ErrorCode::Network,
    };
    let snippet: String = body.chars().take(300).collect();
    IpcError::new(code, format!("{label} a renvoye {status}.")).with_details(serde_json::json!({
        "status": status,
        "body": snippet,
    }))
}
