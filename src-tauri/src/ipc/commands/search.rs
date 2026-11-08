// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes 29 à 31 : recherche dans le projet.

use std::sync::Arc;

use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

use super::St;
use crate::ipc::error::{IpcError, R};
use crate::ipc::events;
use crate::ipc::types::*;
use crate::state::Core;

pub fn start_search(core: &Arc<Core>, req: SearchReq) -> R<JobIdRes> {
    let p = core.require_project()?;
    crate::search::build_regex(&req)?;
    if req.max_results == 0 || req.max_results > crate::search::MAX_RESULTS {
        return Err(IpcError::invalid(
            "maxResults doit être compris entre 1 et 20 000.",
        ));
    }
    let job_id = uuid::Uuid::new_v4().to_string();
    let cancel = CancellationToken::new();
    if let Some((_, old)) = p
        .search_cancel
        .lock()
        .replace((job_id.clone(), cancel.clone()))
    {
        old.cancel();
    }
    let excl: Vec<String> = core
        .setting("files.exclude")
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let overlay = p.overlay.read().clone();
    let em = core.emitter.clone();
    let id = job_id.clone();
    let dir = p.dir.clone();
    std::thread::Builder::new()
        .name("cartouche-search".into())
        .spawn(move || {
            let t = std::time::Instant::now();
            let em2 = em.clone();
            let id2 = id.clone();
            let mut batcher =
                crate::search::Batcher::new(|items: Vec<(String, Vec<SearchMatch>)>| {
                    for (rel, matches) in items {
                        em2.emit(
                            events::SEARCH_RESULTS,
                            &SearchResultsEvent {
                                job_id: id2.clone(),
                                rel,
                                matches,
                            },
                        );
                    }
                });
            let r = crate::search::run_search(&dir, &req, &excl, &overlay, &cancel, |rel, m| {
                batcher.push(rel, m)
            });
            batcher.flush();
            let done = match r {
                Ok(o) => SearchDoneEvent {
                    job_id: id.clone(),
                    total_matches: o.total_matches,
                    total_files: o.total_files,
                    truncated: o.truncated,
                    duration_ms: t.elapsed().as_millis() as u64,
                    error: if cancel.is_cancelled() {
                        Some(IpcError::cancelled())
                    } else {
                        None
                    },
                },
                Err(e) => SearchDoneEvent {
                    job_id: id.clone(),
                    total_matches: 0,
                    total_files: 0,
                    truncated: false,
                    duration_ms: t.elapsed().as_millis() as u64,
                    error: Some(e),
                },
            };
            em.emit(events::SEARCH_DONE, &done);
        })
        .map_err(|e| crate::ipc::error::IpcError::io(&e, "Lancement de la recherche impossible"))?;
    Ok(JobIdRes { job_id })
}

#[tauri::command]
pub async fn search_start(_app: AppHandle, st: St<'_>, req: SearchReq) -> R<JobIdRes> {
    start_search(&st.0, req)
}

#[tauri::command]
pub async fn search_cancel(st: St<'_>, req: JobIdReq) -> R<()> {
    if let Some(p) = st.project() {
        let g = p.search_cancel.lock();
        if let Some((id, c)) = g.as_ref()
            && *id == req.job_id
        {
            c.cancel();
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn search_replace(st: St<'_>, req: ReplaceReq) -> R<ReplaceResult> {
    let p = st.require_project()?;
    let selfw = st.selfw.clone();
    tokio::task::spawn_blocking(move || crate::search::replace(&p.dir, &req, &selfw))
        .await
        .map_err(|e| crate::ipc::error::IpcError::task(&e))?
}
