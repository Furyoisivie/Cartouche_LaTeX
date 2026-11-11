// SPDX-License-Identifier: GPL-3.0-or-later
//! Service d'état des fournisseurs d'IA distants (Palier 1b). Détient la liste
//! des `ProviderConfig` (persistée dans les réglages sous `ai.providers`), un
//! magasin de secrets pour les clés API (jamais dans les réglages, jamais
//! journalisées) et la table d'annulation des chats distants.
//!
//! Garde-fou d'egress : aucun appel distant n'a lieu ici hors d'un `models` ou
//! d'un `chat` explicitement demandé par l'interface pour un `id` donné. Aucune
//! sonde automatique au démarrage ni au sondage.

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use parking_lot::Mutex;
use serde_json::{Map, Value};
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use super::{ProviderConfig, RemoteClient};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::types::{ChatStartReq, ModelInfo, ProviderInfo, ProviderUpsertReq, SettingsScope};
use crate::ollama::{ChatCoalescer, ChatSink};
use crate::secrets::SecretStore;
use crate::state::Core;

/// Clé de réglage sous laquelle la liste des fournisseurs est persistée.
pub const PROVIDERS_KEY: &str = "ai.providers";

pub struct ProviderManager {
    rt: Handle,
    http: reqwest::Client,
    secrets: Arc<dyn SecretStore>,
    /// Liste vivante (source de vérité en mémoire ; copiée vers les réglages à chaque mutation).
    list: Mutex<Vec<ProviderConfig>>,
    /// Chats distants en cours, pour l'annulation.
    chats: Arc<Mutex<HashMap<String, CancellationToken>>>,
    /// Lien faible vers le cœur, câblé après construction pour charger/sauver les
    /// réglages. Vide dans les tests : la liste reste alors seulement en mémoire.
    core: Mutex<Weak<Core>>,
}

impl ProviderManager {
    pub fn new(rt: Handle, http: reqwest::Client, secrets: Arc<dyn SecretStore>) -> Arc<Self> {
        Arc::new(Self {
            rt,
            http,
            secrets,
            list: Mutex::new(Vec::new()),
            chats: Arc::new(Mutex::new(HashMap::new())),
            core: Mutex::new(Weak::new()),
        })
    }

    /// Câble le cœur (production) puis charge la liste depuis les réglages.
    pub fn attach(&self, core: &Arc<Core>) {
        *self.core.lock() = Arc::downgrade(core);
        let v = core.setting(PROVIDERS_KEY);
        *self.list.lock() = serde_json::from_value(v).unwrap_or_default();
    }

    /// Persiste la liste courante dans les réglages (`ai.providers`). Sans cœur
    /// câblé (tests), c'est un no-op : la liste vit en mémoire.
    fn save(&self) {
        let Some(core) = self.core.lock().upgrade() else {
            return;
        };
        let list = self.list.lock().clone();
        let value = serde_json::to_value(&list).unwrap_or_else(|_| Value::Array(vec![]));
        let mut patch = Map::new();
        patch.insert(PROVIDERS_KEY.to_string(), value);
        if let Err(e) = core
            .settings
            .lock()
            .apply_patch(SettingsScope::User, &patch)
        {
            tracing::warn!("persistance des fournisseurs impossible : {}", e.message);
        }
    }

    fn config(&self, id: &str) -> Result<ProviderConfig, IpcError> {
        self.list
            .lock()
            .iter()
            .find(|c| c.id == id)
            .cloned()
            .ok_or_else(|| IpcError::not_found(format!("Fournisseur « {id} »")))
    }

    fn info(&self, c: &ProviderConfig) -> ProviderInfo {
        ProviderInfo {
            id: c.id.clone(),
            kind: c.kind,
            label: c.label.clone(),
            base_url: c.base_url.clone(),
            enabled: c.enabled,
            default_model: c.default_model.clone(),
            is_remote: c.is_remote(),
            has_key: self.secrets.has(&c.id),
        }
    }

    /// Liste des fournisseurs pour l'interface : `isRemote` et `hasKey` calculés,
    /// la clé API n'est jamais renvoyée.
    pub fn list(&self) -> Vec<ProviderInfo> {
        self.list.lock().iter().map(|c| self.info(c)).collect()
    }

    /// Ajoute ou met à jour un fournisseur (par `id`). Les clés API passent par
    /// `set_key`, pas par ici.
    pub fn upsert(&self, req: ProviderUpsertReq) -> Result<ProviderInfo, IpcError> {
        if req.id.trim().is_empty() {
            return Err(IpcError::invalid("Identifiant de fournisseur vide."));
        }
        if !(req.base_url.starts_with("http://") || req.base_url.starts_with("https://")) {
            return Err(IpcError::invalid(
                "URL http(s) attendue pour l'hôte du fournisseur.",
            ));
        }
        let cfg = ProviderConfig {
            id: req.id,
            kind: req.kind,
            label: req.label,
            base_url: req.base_url.trim_end_matches('/').to_string(),
            enabled: req.enabled,
            default_model: req.default_model.filter(|m| !m.is_empty()),
        };
        {
            let mut list = self.list.lock();
            match list.iter_mut().find(|c| c.id == cfg.id) {
                Some(existing) => *existing = cfg.clone(),
                None => list.push(cfg.clone()),
            }
        }
        self.save();
        Ok(self.info(&cfg))
    }

    /// Supprime un fournisseur et sa clé API. Idempotent.
    pub fn remove(&self, id: &str) -> Result<(), IpcError> {
        let removed = {
            let mut list = self.list.lock();
            let before = list.len();
            list.retain(|c| c.id != id);
            before != list.len()
        };
        if removed {
            self.secrets.delete(id)?;
            self.save();
        }
        Ok(())
    }

    /// Définit (ou efface, si `key` est vide) la clé API d'un fournisseur existant.
    pub fn set_key(&self, id: &str, key: &str) -> Result<(), IpcError> {
        // Le fournisseur doit exister, pour éviter des clés orphelines.
        self.config(id)?;
        if key.is_empty() {
            self.secrets.delete(id)
        } else {
            self.secrets.set(id, key)
        }
    }

    /// Liste les modèles d'un fournisseur distant (`list_models` via `RemoteClient`).
    pub async fn models(&self, id: &str) -> Result<Vec<ModelInfo>, IpcError> {
        let cfg = self.config(id)?;
        let key = self.secrets.get(id)?;
        let client = RemoteClient::from_config(self.http.clone(), &cfg, key)?;
        client.list_models(&CancellationToken::new()).await
    }

    /// Démarre un chat distant en flux, avec la même coalescence et la même
    /// séquence d'événements que le chat Ollama local. Renvoie l'identifiant de
    /// requête (pour l'annulation).
    pub async fn chat(
        &self,
        id: &str,
        req: ChatStartReq,
        _keep_alive: String,
        sink: Arc<dyn ChatSink>,
    ) -> Result<String, IpcError> {
        if req.model.trim().is_empty() || req.messages.is_empty() {
            return Err(IpcError::invalid("Modèle ou messages manquants."));
        }
        let cfg = self.config(id)?;
        if !cfg.enabled {
            return Err(IpcError::new(
                ErrorCode::Unavailable,
                format!("Le fournisseur « {} » est désactivé.", cfg.label),
            ));
        }
        let key = self.secrets.get(id)?;
        let client = RemoteClient::from_config(self.http.clone(), &cfg, key)?;

        let rid = uuid::Uuid::new_v4().to_string();
        let cancel = CancellationToken::new();
        self.chats.lock().insert(rid.clone(), cancel.clone());
        let chats = self.chats.clone();
        let done_id = rid.clone();
        self.rt.spawn(async move {
            let coalescer = ChatCoalescer::start(sink);
            let end = client
                .chat_stream(&req, &cancel, |content, thinking| {
                    coalescer.push(content, thinking);
                })
                .await;
            chats.lock().remove(&done_id);
            coalescer.finish(end);
        });
        Ok(rid)
    }

    pub fn chat_cancel(&self, id: &str) {
        if let Some(c) = self.chats.lock().get(id) {
            c.cancel();
        }
    }

    /// Arrêt propre : annule tous les chats distants en cours.
    pub fn shutdown(&self) {
        for (_, c) in self.chats.lock().drain() {
            c.cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::types::{ChatMessage, ChatOptions, ChatRole, ChatStreamEvent};
    use crate::provider::ProviderKind;
    use crate::secrets::MemoryStore;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn manager() -> (Arc<ProviderManager>, Arc<MemoryStore>) {
        let secrets = Arc::new(MemoryStore::default());
        let mgr = ProviderManager::new(
            Handle::current(),
            reqwest::Client::new(),
            secrets.clone() as Arc<dyn SecretStore>,
        );
        // Pas de cœur câblé : persistance en mémoire seule.
        (mgr, secrets)
    }

    fn upsert_req(id: &str, base_url: &str) -> ProviderUpsertReq {
        ProviderUpsertReq {
            id: id.to_string(),
            kind: ProviderKind::OpenaiCompat,
            label: "Test".into(),
            base_url: base_url.to_string(),
            enabled: true,
            default_model: Some("gpt".into()),
        }
    }

    #[tokio::test]
    async fn upsert_list_and_remove() {
        let (mgr, _s) = manager();
        assert!(mgr.list().is_empty());
        let info = mgr
            .upsert(upsert_req("openai", "https://api.openai.com/"))
            .unwrap();
        assert_eq!(info.id, "openai");
        assert!(info.is_remote);
        assert!(!info.has_key);
        // base_url normalisée (slash final retiré).
        assert_eq!(info.base_url, "https://api.openai.com");
        // Mise à jour en place (même id, pas de doublon).
        mgr.upsert(upsert_req("openai", "https://example.test"))
            .unwrap();
        assert_eq!(mgr.list().len(), 1);
        mgr.remove("openai").unwrap();
        assert!(mgr.list().is_empty());
        // Suppression idempotente.
        mgr.remove("openai").unwrap();
    }

    #[tokio::test]
    async fn set_key_tracks_has_key_and_deletes_on_empty() {
        let (mgr, secrets) = manager();
        mgr.upsert(upsert_req("p", "https://h.test")).unwrap();
        assert!(!mgr.list()[0].has_key);
        mgr.set_key("p", "sk-123").unwrap();
        assert!(mgr.list()[0].has_key);
        assert_eq!(secrets.get("p").unwrap().as_deref(), Some("sk-123"));
        // Clé vide = suppression.
        mgr.set_key("p", "").unwrap();
        assert!(!mgr.list()[0].has_key);
        // remove efface aussi la clé.
        mgr.set_key("p", "sk-456").unwrap();
        mgr.remove("p").unwrap();
        assert_eq!(secrets.get("p").unwrap(), None);
    }

    #[tokio::test]
    async fn set_key_on_unknown_provider_is_not_found() {
        let (mgr, _s) = manager();
        let e = mgr.set_key("inconnu", "sk").unwrap_err();
        assert_eq!(e.code, ErrorCode::NotFound);
    }

    #[tokio::test]
    async fn models_via_simulated_openai_server() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [{ "id": "gpt-4o" }, { "id": "o1-mini" }]
            })))
            .mount(&server)
            .await;
        let (mgr, _s) = manager();
        mgr.upsert(upsert_req("openai", &server.uri())).unwrap();
        let models = mgr.models("openai").await.unwrap();
        let names: Vec<_> = models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["gpt-4o", "o1-mini"]);
    }

    #[tokio::test]
    async fn models_unknown_provider_is_not_found() {
        let (mgr, _s) = manager();
        let e = mgr.models("absent").await.unwrap_err();
        assert_eq!(e.code, ErrorCode::NotFound);
    }

    struct RecordingChatSink(Mutex<Vec<ChatStreamEvent>>);
    impl ChatSink for RecordingChatSink {
        fn send(&self, ev: ChatStreamEvent) {
            self.0.lock().push(ev);
        }
    }

    fn chat_req(model: &str) -> ChatStartReq {
        ChatStartReq {
            model: model.to_string(),
            messages: vec![ChatMessage {
                role: ChatRole::User,
                content: "Bonjour".into(),
            }],
            options: ChatOptions {
                num_ctx: 4096,
                temperature: 0.2,
                top_p: None,
                num_predict: None,
                seed: None,
                stop: None,
            },
            keep_alive: None,
            format: None,
            think: None,
            provider_id: Some("openai".into()),
        }
    }

    #[tokio::test]
    async fn chat_streams_deltas_into_sink() {
        let server = MockServer::start().await;
        let body = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Bonjour \"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"à toi\"},\"finish_reason\":\"stop\"}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":3}}\n\n",
            "data: [DONE]\n\n",
        );
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/event-stream")
                    .set_body_string(body),
            )
            .mount(&server)
            .await;
        let (mgr, _s) = manager();
        mgr.upsert(upsert_req("openai", &server.uri())).unwrap();
        mgr.set_key("openai", "sk-x").unwrap();
        let sink = Arc::new(RecordingChatSink(Mutex::new(Vec::new())));
        let rid = mgr
            .chat("openai", chat_req("gpt"), "10m".into(), sink.clone())
            .await
            .unwrap();
        assert!(!rid.is_empty());
        // Attendre la fin du flux (événement Done).
        let ok = wait_done(&sink).await;
        assert!(ok, "le flux doit se terminer par Done");
        let evs = sink.0.lock();
        let text: String = evs
            .iter()
            .filter_map(|e| match e {
                ChatStreamEvent::Delta { content, .. } => Some(content.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(text, "Bonjour à toi");
        assert!(matches!(evs.last(), Some(ChatStreamEvent::Done { .. })));
        // Aucun événement Loading pour un fournisseur distant.
        assert!(
            !evs.iter()
                .any(|e| matches!(e, ChatStreamEvent::Loading { .. }))
        );
    }

    #[tokio::test]
    async fn chat_on_disabled_provider_is_unavailable() {
        let (mgr, _s) = manager();
        mgr.upsert(ProviderUpsertReq {
            enabled: false,
            ..upsert_req("off", "https://h.test")
        })
        .unwrap();
        let sink = Arc::new(RecordingChatSink(Mutex::new(Vec::new())));
        let e = mgr
            .chat("off", chat_req("gpt"), "10m".into(), sink)
            .await
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::Unavailable);
    }

    async fn wait_done(sink: &Arc<RecordingChatSink>) -> bool {
        for _ in 0..200 {
            if sink.0.lock().iter().any(|e| {
                matches!(
                    e,
                    ChatStreamEvent::Done { .. } | ChatStreamEvent::Error { .. }
                )
            }) {
                return true;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        false
    }
}
