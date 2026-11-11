// SPDX-License-Identifier: GPL-3.0-or-later
//! Service Ollama : état (sonde 15 s, 3 s pendant `starting`), modèles
//! (cache `/api/show` par digest, persistant), téléchargements, chat en flux
//! coalescé à 16 ms, lancement de `ollama serve` détaché.

pub mod client;
pub mod server;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::{self, Emitter, Throttle};
use crate::ipc::types::*;
use client::{ChatEnd, OllamaClient, ShowInfo};

pub const POLL: Duration = Duration::from_secs(15);
pub const POLL_STARTING: Duration = Duration::from_secs(3);
pub const START_TIMEOUT: Duration = Duration::from_secs(20);
pub const COALESCE: Duration = Duration::from_millis(16);

/// Destination des événements de chat (canal Tauri en production).
pub trait ChatSink: Send + Sync + 'static {
    fn send(&self, ev: ChatStreamEvent);
}

/// Tampon partagé de coalescence : (contenu, raisonnement, horodatage du premier
/// delta non vidé). Mutualisé entre le chat Ollama local et les fournisseurs distants.
type Pending = Arc<Mutex<(String, String, Option<Instant>)>>;

fn flush_pending(p: &Pending, sink: &Arc<dyn ChatSink>) {
    let (c, t) = {
        let mut g = p.lock();
        g.2 = None;
        (std::mem::take(&mut g.0), std::mem::take(&mut g.1))
    };
    if !c.is_empty() || !t.is_empty() {
        sink.send(ChatStreamEvent::Delta {
            content: c,
            thinking: if t.is_empty() { None } else { Some(t) },
        });
    }
}

/// Coalescence à 16 ms des deltas d'un flux de chat vers un `ChatSink`. Partagée
/// par le chat Ollama local et les fournisseurs distants : même tampon, même
/// cadence, même séquence d'événements (`Delta`*, puis `Done` ou `Error`). Le
/// `Loading` éventuel est émis par l'appelant avant le flux.
pub struct ChatCoalescer {
    pending: Pending,
    sink: Arc<dyn ChatSink>,
    ticker_stop: CancellationToken,
}

impl ChatCoalescer {
    /// Démarre la cadence de vidage périodique (flux lent). À appeler depuis une
    /// tâche de la boucle d'exécution.
    pub fn start(sink: Arc<dyn ChatSink>) -> Self {
        let pending: Pending = Arc::new(Mutex::new((String::new(), String::new(), None)));
        let ticker_stop = CancellationToken::new();
        let p = pending.clone();
        let s = sink.clone();
        let stop = ticker_stop.clone();
        tokio::spawn(async move {
            let mut iv = tokio::time::interval(COALESCE);
            loop {
                tokio::select! {
                    _ = iv.tick() => {
                        let due = p.lock().2.is_some_and(|t| t.elapsed() >= COALESCE);
                        if due { flush_pending(&p, &s); }
                    }
                    _ = stop.cancelled() => break,
                }
            }
        });
        Self {
            pending,
            sink,
            ticker_stop,
        }
    }

    /// Accumule un delta (appelé depuis le callback du client, `content` et
    /// `thinking` selon la convention Ollama).
    pub fn push(&self, content: &str, thinking: Option<&str>) {
        let mut g = self.pending.lock();
        g.0.push_str(content);
        if let Some(t) = thinking {
            g.1.push_str(t);
        }
        if g.2.is_none() {
            g.2 = Some(Instant::now());
        }
    }

    /// Fin du flux : arrête la cadence, vide un dernier delta, émet `Done` ou `Error`.
    pub fn finish(self, end: ChatEnd) {
        self.ticker_stop.cancel();
        flush_pending(&self.pending, &self.sink);
        match end {
            ChatEnd::Done { stats, done_reason } => {
                self.sink.send(ChatStreamEvent::Done { stats, done_reason });
            }
            ChatEnd::Error(e) => self.sink.send(ChatStreamEvent::Error { error: e }),
        }
    }
}

pub struct OllamaService {
    me: Weak<OllamaService>,
    rt: Handle,
    emitter: Emitter,
    http: reqwest::Client,
    host: Mutex<String>,
    enabled: Mutex<bool>,
    status: Mutex<OllamaStatus>,
    show_cache: Mutex<HashMap<String, ShowInfo>>,
    cache_path: PathBuf,
    pulls: Mutex<HashMap<String, (String, CancellationToken)>>,
    chats: Mutex<HashMap<String, CancellationToken>>,
    poll_cancel: CancellationToken,
    pub binary: Mutex<Option<PathBuf>>,
    pub last_first_token_ms: Mutex<Option<u64>>,
    pub last_tps: Mutex<Option<f64>>,
    starting_until: Mutex<Option<Instant>>,
}

impl OllamaService {
    pub fn new(
        rt: Handle,
        emitter: Emitter,
        http: reqwest::Client,
        cache_path: PathBuf,
    ) -> Arc<Self> {
        let cache: HashMap<String, ShowInfo> = std::fs::read(&cache_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let host = "http://127.0.0.1:11434".to_string();
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            rt,
            emitter,
            http,
            status: Mutex::new(OllamaStatus {
                state: OllamaState::Offline,
                host: host.clone(),
                version: None,
                binary_path: None,
                loaded: vec![],
                checked_at_ms: 0,
            }),
            host: Mutex::new(host),
            enabled: Mutex::new(true),
            show_cache: Mutex::new(cache),
            cache_path,
            pulls: Mutex::new(HashMap::new()),
            chats: Mutex::new(HashMap::new()),
            poll_cancel: CancellationToken::new(),
            binary: Mutex::new(None),
            last_first_token_ms: Mutex::new(None),
            last_tps: Mutex::new(None),
            starting_until: Mutex::new(None),
        })
    }

    pub fn configure(&self, host: &str, enabled: bool) {
        let h = host.trim_end_matches('/').to_string();
        let changed = *self.host.lock() != h;
        *self.host.lock() = h.clone();
        *self.enabled.lock() = enabled;
        if changed {
            self.status.lock().host = h;
        }
    }

    pub fn client(&self) -> OllamaClient {
        OllamaClient::new(self.http.clone(), &self.host.lock())
    }

    pub fn enabled(&self) -> bool {
        *self.enabled.lock()
    }

    pub fn current(&self) -> OllamaStatus {
        self.status.lock().clone()
    }

    /// Sonde `/api/version` puis `/api/ps` ; émet `ollama://status` si l'état change.
    pub async fn probe(&self) -> OllamaStatus {
        let host = self.host.lock().clone();
        let binary = self.binary.lock().clone().or_else(server::find_binary);
        *self.binary.lock() = binary.clone();
        let mut st = OllamaStatus {
            state: OllamaState::Offline,
            host: host.clone(),
            version: None,
            binary_path: binary.as_deref().map(crate::files::paths::display_abs),
            loaded: vec![],
            checked_at_ms: now_ms(),
        };
        if !self.enabled() {
            // Aucune sonde réseau si l'IA est désactivée (AI-16).
            st.state = if binary.is_some() {
                OllamaState::Offline
            } else {
                OllamaState::NotInstalled
            };
        } else {
            let c = self.client();
            match c.version().await {
                Ok(v) => {
                    st.state = OllamaState::Online;
                    st.version = Some(v);
                    st.loaded = c.ps().await.unwrap_or_default();
                    *self.starting_until.lock() = None;
                }
                Err(_) => {
                    let starting = self
                        .starting_until
                        .lock()
                        .is_some_and(|t| Instant::now() < t);
                    st.state = if starting {
                        OllamaState::Starting
                    } else if binary.is_none() {
                        OllamaState::NotInstalled
                    } else {
                        OllamaState::Offline
                    };
                }
            }
        }
        let changed = {
            let mut cur = self.status.lock();
            let ch = cur.state != st.state
                || cur.version != st.version
                || cur.host != st.host
                || names(&cur.loaded) != names(&st.loaded);
            *cur = st.clone();
            ch
        };
        if changed {
            self.emitter.emit(events::OLLAMA_STATUS, &st);
        }
        st
    }

    /// Sondage périodique (15 s, 3 s pendant `starting`).
    pub fn start_polling(&self) {
        let me = self.me.clone();
        let cancel = self.poll_cancel.clone();
        self.rt.spawn(async move {
            loop {
                let Some(svc) = me.upgrade() else { return };
                let st = svc.probe().await;
                let wait = if st.state == OllamaState::Starting {
                    POLL_STARTING
                } else {
                    POLL
                };
                drop(svc);
                tokio::select! {
                    _ = tokio::time::sleep(wait) => {}
                    _ = cancel.cancelled() => return,
                }
            }
        });
    }

    pub fn shutdown(&self) {
        self.poll_cancel.cancel();
        for (_, c) in self.chats.lock().drain() {
            c.cancel();
        }
        for (_, (_, c)) in self.pulls.lock().drain() {
            c.cancel();
        }
    }

    /// `ollama_start_server` : lance `ollama serve` détaché, attend `/api/version` (20 s).
    pub async fn start_server(&self) -> Result<OllamaStatus, IpcError> {
        let bin = self
            .binary
            .lock()
            .clone()
            .or_else(server::find_binary)
            .ok_or_else(|| IpcError::unavailable("Ollama n'est pas installé."))?;
        let log = server::spawn_detached(&bin, &self.host.lock()).map_err(|e| {
            IpcError::new(
                ErrorCode::SpawnFailed,
                format!("Lancement de « ollama serve » impossible : {e}"),
            )
        })?;
        *self.starting_until.lock() = Some(Instant::now() + START_TIMEOUT);
        {
            let mut s = self.status.lock();
            s.state = OllamaState::Starting;
            s.checked_at_ms = now_ms();
        }
        self.emitter.emit(events::OLLAMA_STATUS, &self.current());
        let deadline = Instant::now() + START_TIMEOUT;
        while Instant::now() < deadline {
            if self.client().version().await.is_ok() {
                return Ok(self.probe().await);
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        *self.starting_until.lock() = None;
        let st = self.probe().await;
        Err(IpcError::new(ErrorCode::Timeout, "Ollama n'a pas répondu dans les 20 s après le lancement de « ollama serve ».").with_details(serde_json::json!({ "log": log.map(|l| crate::files::paths::display_abs(&l)), "state": st.state })))
    }

    /// `ollama_list_models` : `/api/tags` + `/api/show` (cache par digest) + `/api/ps`.
    pub async fn list_models(&self) -> Result<Vec<ModelInfo>, IpcError> {
        let c = self.client();
        let tags = c.tags().await?;
        let loaded = c.ps().await.unwrap_or_default();
        let mut out = Vec::with_capacity(tags.len());
        let mut cache_dirty = false;
        for t in tags {
            let cached = self.show_cache.lock().get(&t.digest).cloned();
            let info = match cached {
                Some(i) if !t.digest.is_empty() => i,
                _ => match c.show(&t.name).await {
                    Ok(i) => {
                        if !t.digest.is_empty() {
                            self.show_cache.lock().insert(t.digest.clone(), i.clone());
                            cache_dirty = true;
                        }
                        i
                    }
                    Err(_) => ShowInfo {
                        capabilities: vec![],
                        template: String::new(),
                        context_length: None,
                    },
                },
            };
            let d = t.details.clone().unwrap_or_default();
            out.push(ModelInfo {
                roles: client::roles(&info.capabilities, &info.template),
                loaded: loaded.iter().any(|l| l.name == t.name),
                name: t.name,
                digest: t.digest,
                size_bytes: t.size,
                family: d.family,
                parameter_size: d.parameter_size,
                quantization: d.quantization_level,
                capabilities: info.capabilities,
                context_length: info.context_length,
                modified_at_ms: t
                    .modified_at
                    .as_deref()
                    .and_then(client::parse_rfc3339_ms)
                    .unwrap_or(0),
            });
        }
        if cache_dirty {
            let snapshot = self.show_cache.lock().clone();
            if let Ok(text) = serde_json::to_vec(&snapshot) {
                if let Some(p) = self.cache_path.parent() {
                    let _ = std::fs::create_dir_all(p);
                }
                let _ = crate::files::atomic::write_atomic(&self.cache_path, &text);
            }
        }
        Ok(out)
    }

    fn require_online(&self) -> Result<(), IpcError> {
        if !self.enabled() {
            return Err(IpcError::new(
                ErrorCode::OllamaOffline,
                "L'IA locale est désactivée (Réglages > IA).",
            ));
        }
        Ok(())
    }

    /// `ollama_pull` : téléchargement en tâche de fond, progression limitée à 4/s.
    pub async fn pull(&self, model: &str) -> Result<String, IpcError> {
        self.require_online()?;
        if self.pulls.lock().values().any(|(m, _)| m == model) {
            return Err(IpcError::new(
                ErrorCode::Busy,
                format!("{model} est déjà en cours de téléchargement."),
            ));
        }
        self.client().version().await?;
        let id = uuid::Uuid::new_v4().to_string();
        let cancel = CancellationToken::new();
        self.pulls
            .lock()
            .insert(id.clone(), (model.to_string(), cancel.clone()));
        let me = self.me.clone();
        let model = model.to_string();
        let pid = id.clone();
        self.rt.spawn(async move {
            let Some(svc) = me.upgrade() else { return };
            let throttle = Throttle::per_second(4);
            let em = svc.emitter.clone();
            let r = svc
                .client()
                .pull(&model, &cancel, |status, done, total| {
                    if throttle.allow(&pid) || status == "success" {
                        em.emit(
                            events::OLLAMA_PULL_PROGRESS,
                            &PullProgressEvent {
                                pull_id: pid.clone(),
                                model: model.clone(),
                                status: status.to_string(),
                                completed_bytes: done,
                                total_bytes: total,
                            },
                        );
                    }
                })
                .await;
            svc.pulls.lock().remove(&pid);
            let (ok, error) = match r {
                Ok(()) => (true, None),
                Err(e) => (false, Some(e)),
            };
            svc.emitter.emit(
                events::OLLAMA_PULL_DONE,
                &PullDoneEvent {
                    pull_id: pid.clone(),
                    model: model.clone(),
                    ok,
                    error,
                },
            );
        });
        Ok(id)
    }

    pub fn pull_cancel(&self, id: &str) -> Result<(), IpcError> {
        match self.pulls.lock().get(id) {
            Some((_, c)) => {
                c.cancel();
                Ok(())
            }
            None => Err(IpcError::not_found("Téléchargement")),
        }
    }

    /// `ai_chat_start` : vérifications synchrones puis flux sur `sink`.
    pub async fn chat_start(
        &self,
        req: ChatStartReq,
        keep_alive: String,
        sink: Arc<dyn ChatSink>,
    ) -> Result<String, IpcError> {
        self.require_online()?;
        if req.model.trim().is_empty() || req.messages.is_empty() {
            return Err(IpcError::invalid("Modèle ou messages manquants."));
        }
        let c = self.client();
        // Modèle chargé ? (événement `loading`) ; modèle installé ?
        let loaded = match c.ps().await {
            Ok(l) => l,
            Err(e) if e.code == ErrorCode::OllamaOffline => return Err(e),
            Err(_) => vec![],
        };
        let is_loaded = loaded
            .iter()
            .any(|m| m.name == req.model || m.name == format!("{}:latest", req.model));
        let mut size = None;
        if !is_loaded {
            let tags = c.tags().await?;
            match tags
                .iter()
                .find(|t| t.name == req.model || t.name == format!("{}:latest", req.model))
            {
                Some(t) => size = Some(t.size),
                None => {
                    return Err(IpcError::new(
                        ErrorCode::ModelNotFound,
                        format!(
                            "Modèle {} introuvable. Téléchargez-le ou choisissez un autre modèle.",
                            req.model
                        ),
                    ));
                }
            }
        }
        let id = uuid::Uuid::new_v4().to_string();
        let cancel = CancellationToken::new();
        self.chats.lock().insert(id.clone(), cancel.clone());
        let me = self.me.clone();
        let rid = id.clone();
        self.rt.spawn(async move {
            let Some(svc) = me.upgrade() else { return };
            if !is_loaded {
                sink.send(ChatStreamEvent::Loading {
                    model: req.model.clone(),
                    size_bytes: size,
                });
            }
            // Coalescence partagée (identique au chemin des fournisseurs distants).
            let coalescer = ChatCoalescer::start(sink);
            let end = svc
                .client()
                .chat_stream(&req, &keep_alive, &cancel, |content, thinking| {
                    coalescer.push(content, thinking);
                })
                .await;
            if let ChatEnd::Done { stats, .. } = &end {
                *svc.last_first_token_ms.lock() = stats.first_token_ms;
                *svc.last_tps.lock() = stats.tokens_per_second;
            }
            svc.chats.lock().remove(&rid);
            coalescer.finish(end);
        });
        Ok(id)
    }

    pub fn chat_cancel(&self, id: &str) {
        if let Some(c) = self.chats.lock().get(id) {
            c.cancel();
        }
    }
}

fn names(l: &[LoadedModel]) -> Vec<&str> {
    l.iter().map(|m| m.name.as_str()).collect()
}
