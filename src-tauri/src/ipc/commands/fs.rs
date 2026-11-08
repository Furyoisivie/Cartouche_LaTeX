// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes 32 à 36 : fichiers du projet.

use super::St;
use crate::ipc::error::{IpcError, R};
use crate::ipc::types::*;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| IpcError::internal(e.to_string()))?
}

#[tauri::command]
pub async fn fs_read_file(st: St<'_>, req: FsReadFileReq) -> R<FileContent> {
    let p = st.require_project()?;
    blocking(move || crate::files::read_file(&p.dir, &req.rel, req.encoding)).await
}

#[tauri::command]
pub async fn fs_write_file(st: St<'_>, req: WriteFileReq) -> R<WriteResult> {
    let p = st.require_project()?;
    let sw = st.selfw.clone();
    blocking(move || crate::files::write_file(&p.dir, &req, &sw)).await
}

#[tauri::command]
pub async fn fs_create(st: St<'_>, req: FsCreateReq) -> R<FsEntry> {
    let p = st.require_project()?;
    let sw = st.selfw.clone();
    blocking(move || crate::files::create(&p.dir, &req.rel, req.kind, &sw)).await
}

#[tauri::command]
pub async fn fs_rename(st: St<'_>, req: FsRenameReq) -> R<()> {
    let p = st.require_project()?;
    let sw = st.selfw.clone();
    blocking(move || crate::files::rename(&p.dir, &req.from_rel, &req.to_rel, &sw)).await
}

#[tauri::command]
pub async fn fs_delete(st: St<'_>, req: RelReq) -> R<()> {
    let p = st.require_project()?;
    let sw = st.selfw.clone();
    blocking(move || crate::files::delete(&p.dir, &req.rel, &sw)).await
}
