// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes IPC de la base de connaissances (Palier 2 tranche D).
//! 3 commandes : recherche, ingestion d'un dossier, statistiques.
//! Les embeddings vivants arrivent en tranche E ; d'ici là, `hybrid` retombe
//! sur FTS5.

use std::path::Path;

use super::St;
use crate::ipc::error::R;
use crate::ipc::types::*;

#[tauri::command]
pub async fn kb_search(st: St<'_>, req: KbSearchReq) -> R<Vec<KbSearchHit>> {
    st.kb.search(req.mode, &req.query, req.limit).await
}

#[tauri::command]
pub async fn kb_ingest_folder(st: St<'_>, req: KbIngestFolderReq) -> R<KbIngestionSummary> {
    st.kb.ingest_folder(req.source_kind, Path::new(&req.root))
}

#[tauri::command]
pub async fn kb_stats(st: St<'_>) -> R<KbStatsInfo> {
    st.kb.stats()
}

#[tauri::command]
pub async fn kb_embed_pending(st: St<'_>, req: KbEmbedPendingReq) -> R<KbEmbedPendingRes> {
    let processed = st.kb.embed_pending(req.batch).await?;
    Ok(KbEmbedPendingRes { processed })
}
