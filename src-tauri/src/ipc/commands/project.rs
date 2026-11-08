// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes 19 à 28 : projet.

use tauri::AppHandle;

use super::St;
use crate::ipc::error::R;
use crate::ipc::types::*;

#[tauri::command]
pub async fn project_open(_app: AppHandle, st: St<'_>, req: PathReq) -> R<ProjectInfo> {
    let core = st.0.clone();
    tokio::task::spawn_blocking(move || core.open_project(&req.path))
        .await
        .map_err(|e| crate::ipc::error::IpcError::internal(e.to_string()))?
}

#[tauri::command]
pub async fn project_close(st: St<'_>) -> R<()> {
    st.close_project();
    Ok(())
}

#[tauri::command]
pub async fn project_recent_list(st: St<'_>) -> R<Vec<RecentProject>> {
    Ok(st.recents.lock().list())
}

#[tauri::command]
pub async fn project_recent_remove(st: St<'_>, req: PathReq) -> R<Vec<RecentProject>> {
    let mut r = st.recents.lock();
    r.remove(&req.path);
    r.save(&st.dirs.recent());
    Ok(r.list())
}

#[tauri::command]
pub async fn project_set_trust(st: St<'_>, req: ProjectSetTrustReq) -> R<ProjectInfo> {
    st.set_trust(req.trusted)
}

#[tauri::command]
pub async fn project_set_root(_app: AppHandle, st: St<'_>, req: RelOptReq) -> R<RootInfo> {
    let core = st.0.clone();
    let r = tokio::task::spawn_blocking(move || core.set_root(req.rel))
        .await
        .map_err(|e| crate::ipc::error::IpcError::internal(e.to_string()))??;
    if let Some(p) = st.project() {
        st.0.schedule_outline(&p);
    }
    Ok(r)
}

#[tauri::command]
pub async fn project_set_active_file(_app: AppHandle, st: St<'_>, req: RelOptReq) -> R<RootInfo> {
    let core = st.0.clone();
    tokio::task::spawn_blocking(move || core.set_active(req.rel))
        .await
        .map_err(|e| crate::ipc::error::IpcError::internal(e.to_string()))?
}

#[tauri::command]
pub async fn project_list_files(st: St<'_>) -> R<FileTreeSnapshot> {
    st.file_tree()
}

#[tauri::command]
pub async fn project_get_outline(st: St<'_>) -> R<Outline> {
    let core = st.0.clone();
    tokio::task::spawn_blocking(move || core.outline())
        .await
        .map_err(|e| crate::ipc::error::IpcError::internal(e.to_string()))?
}

#[tauri::command]
pub async fn editor_state_report(st: St<'_>, req: EditorStateReport) -> R<()> {
    st.0.editor_report(req)
}
