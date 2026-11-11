// SPDX-License-Identifier: GPL-3.0-or-later
//! Enveloppe autour de la crate `kb` : garde une connexion SQLite partagée,
//! expose les opérations aux commandes IPC. Les méthodes sont synchrones
//! pour tout ce qui touche à SQLite ; celles qui touchent Ollama (embedding)
//! sont async. Les commandes IPC appellent directement : opérations courtes,
//! pas de thread pool dédié pour l'instant.
//!
//! Dégradation douce : si l'embedder n'est pas configuré ou si Ollama ne
//! répond pas / n'a pas le modèle d'embedding, les documents vivent sans
//! vecteur et `search` mode `hybrid` retombe sur FTS5. Rien ne panique.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::types::{
    KbIngestionSummary, KbSearchHit, KbSearchMode, KbSourceCount, KbSourceKind, KbStatsInfo,
};
use crate::ollama::OllamaService;

/// Modèle d'embedding Ollama retenu (dimensions 768, cohérent avec la table
/// `doc_vec FLOAT[768]`).
pub const DEFAULT_EMBED_MODEL: &str = "nomic-embed-text";

pub struct KbService {
    kb: Mutex<kb::Kb>,
    /// Ollama local pour calculer les embeddings. Optionnel : les tests
    /// d'intégration l'omettent, et une app sans Ollama fonctionne quand
    /// même (sans recherche vectorielle).
    ollama: Option<Arc<OllamaService>>,
    embed_model: String,
}

impl KbService {
    /// Ouvre la base. Si `ollama` est fourni, les commandes qui calculent des
    /// embeddings l'utilisent ; sinon elles retournent `Ok(None)` ou dégradent.
    pub fn open(
        path: &Path,
        ollama: Option<Arc<OllamaService>>,
    ) -> Result<Arc<Self>, IpcError> {
        let kb = kb::Kb::open(path).map_err(map_err)?;
        Ok(Arc::new(Self {
            kb: Mutex::new(kb),
            ollama,
            embed_model: DEFAULT_EMBED_MODEL.to_string(),
        }))
    }

    /// Base en mémoire + optionnellement un embedder (tests et outils).
    #[cfg(test)]
    pub fn open_in_memory(ollama: Option<Arc<OllamaService>>) -> Result<Arc<Self>, IpcError> {
        let kb = kb::Kb::open_in_memory().map_err(map_err)?;
        Ok(Arc::new(Self {
            kb: Mutex::new(kb),
            ollama,
            embed_model: DEFAULT_EMBED_MODEL.to_string(),
        }))
    }

    /// Calcule l'embedding d'un texte si l'embedder est présent. Retourne
    /// `Ok(None)` si aucun embedder n'est configuré ou si Ollama ne répond
    /// pas (dégradation douce : jamais d'erreur bloquante).
    pub async fn embed_query(&self, text: &str) -> Option<Vec<f32>> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let ollama = self.ollama.as_ref()?;
        let client = ollama.client();
        let cancel = CancellationToken::new();
        match client.embed(&self.embed_model, text, &cancel).await {
            Ok(v) if v.len() == kb::EMBEDDING_DIM => Some(v),
            Ok(v) => {
                tracing::warn!(
                    "dimension d'embedding inattendue : {} (attendue {})",
                    v.len(),
                    kb::EMBEDDING_DIM
                );
                None
            }
            Err(e) => {
                tracing::debug!("embed_query indisponible : {}", e.message);
                None
            }
        }
    }

    pub async fn search(
        &self,
        mode: KbSearchMode,
        query: &str,
        limit: u32,
    ) -> Result<Vec<KbSearchHit>, IpcError> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let limit = limit.clamp(1, 500) as usize;
        let hits = match mode {
            KbSearchMode::Fts => {
                let kb = self.kb.lock();
                kb.search_fts(query, limit).map_err(map_err)?
            }
            KbSearchMode::Hybrid => {
                // Essaie d'embed la requête : retombe en FTS5 pur si l'embedder
                // n'est pas disponible. Note : `embed_query` est async et peut
                // être long, on relâche le lock SQLite pendant l'appel réseau.
                let embedding = self.embed_query(query).await;
                let kb = self.kb.lock();
                kb.search_hybrid(query, embedding.as_deref(), limit)
                    .map_err(map_err)?
            }
        };
        Ok(hits.into_iter().map(to_ipc).collect())
    }

    pub fn ingest_folder(
        &self,
        kind: KbSourceKind,
        root: &Path,
    ) -> Result<KbIngestionSummary, IpcError> {
        if !root.exists() {
            return Err(IpcError::new(
                ErrorCode::InvalidArgument,
                format!("Le dossier {} n'existe pas.", root.display()),
            ));
        }
        let kb = self.kb.lock();
        let s = match kind {
            KbSourceKind::Cwl => kb::ingest::ingest_cwl_folder(&kb, root),
            KbSourceKind::Sty => kb::ingest::ingest_sty_folder(&kb, root),
            KbSourceKind::PackageDoc => kb::ingest::ingest_package_docs(&kb, root),
            KbSourceKind::Dependency => kb::ingest::ingest_dependencies_folder(&kb, root),
        }
        .map_err(map_err)?;
        Ok(KbIngestionSummary {
            added: s.added,
            updated: s.updated,
            skipped_same: s.skipped_same,
            errors: s.errors,
        })
    }

    /// Traite jusqu'à `batch` documents sans embedding, en calcule un via
    /// Ollama puis l'attache. Retourne le nombre de documents enrichis.
    /// Dégradation douce : si l'embedder est absent, retourne `Ok(0)` ; les
    /// erreurs individuelles ne font pas échouer le lot.
    pub async fn embed_pending(&self, batch: u32) -> Result<u32, IpcError> {
        if self.ollama.is_none() {
            return Ok(0);
        }
        let pending: Vec<(i64, String)> = {
            let kb = self.kb.lock();
            kb.docs_without_embedding(batch as usize).map_err(map_err)?
        };
        if pending.is_empty() {
            return Ok(0);
        }
        let mut done: u32 = 0;
        for (doc_id, content) in pending {
            let v = match self.embed_text_internal(&content).await {
                Some(v) => v,
                None => continue,
            };
            // Nouveau lock court par doc : évite de tenir la connexion
            // SQLite pendant l'appel réseau (qui est déjà terminé ici).
            let kb = self.kb.lock();
            if let Err(e) = kb.attach_embedding(doc_id, &v) {
                tracing::warn!("attach_embedding échoue pour {doc_id}: {e}");
                continue;
            }
            done += 1;
        }
        Ok(done)
    }

    /// Variante interne, same than embed_query mais avec des limites plus
    /// hautes (on accepte des documents qui ne sont pas des requêtes).
    async fn embed_text_internal(&self, text: &str) -> Option<Vec<f32>> {
        let ollama = self.ollama.as_ref()?;
        let client = ollama.client();
        let cancel = CancellationToken::new();
        // Les très longs documents peuvent dépasser le contexte du modèle
        // d'embedding ; dans ce cas Ollama renvoie une erreur et on skip.
        match client.embed(&self.embed_model, text, &cancel).await {
            Ok(v) if v.len() == kb::EMBEDDING_DIM => Some(v),
            Ok(v) => {
                tracing::warn!(
                    "dimension d'embedding inattendue ({} vs {})",
                    v.len(),
                    kb::EMBEDDING_DIM
                );
                None
            }
            Err(e) => {
                tracing::debug!("embed indisponible pour un document : {}", e.message);
                None
            }
        }
    }

    pub fn stats(&self) -> Result<KbStatsInfo, IpcError> {
        let s = self.kb.lock().stats().map_err(map_err)?;
        Ok(KbStatsInfo {
            documents: s.documents,
            bytes_total: s.bytes_total,
            by_source_kind: s
                .by_source_kind
                .into_iter()
                .map(|(kind, count)| KbSourceCount { kind, count })
                .collect(),
        })
    }
}

/// Chemin par défaut de la base (`<data>/knowledge/cartouche.sqlite`).
pub fn default_path(data_dir: &Path) -> PathBuf {
    data_dir.join("knowledge").join("cartouche.sqlite")
}

fn to_ipc(h: kb::SearchHit) -> KbSearchHit {
    KbSearchHit {
        doc_id: h.doc_id,
        source_kind: h.source_kind,
        source_path: h.source_path,
        title: h.title,
        snippet: h.snippet,
        score: h.score,
        meta: h.meta,
    }
}

fn map_err(e: kb::KbError) -> IpcError {
    match e {
        kb::KbError::Invalid(m) => IpcError::new(ErrorCode::InvalidArgument, m),
        kb::KbError::Sql(e) => {
            IpcError::new(ErrorCode::Internal, format!("Base de connaissances : {e}"))
        }
    }
}
