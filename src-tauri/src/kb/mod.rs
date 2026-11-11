// SPDX-License-Identifier: GPL-3.0-or-later
//! Enveloppe autour de la crate `kb` : garde une connexion SQLite partagée,
//! expose les opérations aux commandes IPC. Les méthodes sont synchrones ;
//! les commandes IPC `async` les appellent directement (opérations courtes,
//! pas d'E/S réseau).
//!
//! Les embeddings vivants (Ollama nomic-embed-text) seront branchés en
//! tranche E : ici on s'en passe, `hybrid` retombe donc sur FTS5.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::types::{
    KbIngestionSummary, KbSearchHit, KbSearchMode, KbSourceCount, KbSourceKind, KbStatsInfo,
};

pub struct KbService {
    kb: Mutex<kb::Kb>,
}

impl KbService {
    /// Ouvre la base de connaissances au chemin canonique (`<data>/knowledge/cartouche.sqlite`).
    pub fn open(path: &Path) -> Result<Arc<Self>, IpcError> {
        let kb = kb::Kb::open(path).map_err(map_err)?;
        Ok(Arc::new(Self { kb: Mutex::new(kb) }))
    }

    /// Variante pour les tests : base entièrement en mémoire.
    #[cfg(test)]
    pub fn open_in_memory() -> Result<Arc<Self>, IpcError> {
        let kb = kb::Kb::open_in_memory().map_err(map_err)?;
        Ok(Arc::new(Self { kb: Mutex::new(kb) }))
    }

    pub fn search(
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
                // Pas encore d'embedding de requête : retombe sur FTS5 (le
                // comportement documenté de search_hybrid avec None).
                let kb = self.kb.lock();
                kb.search_hybrid(query, None, limit).map_err(map_err)?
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
