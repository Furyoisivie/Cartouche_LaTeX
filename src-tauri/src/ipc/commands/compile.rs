// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes 37 à 42 : compilation, journal, PDF existant.

use tauri::AppHandle;

use super::St;
use crate::ipc::error::{IpcError, R};
use crate::ipc::types::*;

#[tauri::command]
pub async fn compile_start(_app: AppHandle, st: St<'_>, req: CompileStartReq) -> R<CompileAck> {
    let core = st.0.clone();
    tokio::task::spawn_blocking(move || core.compile.start(&req))
        .await
        .map_err(|e| IpcError::internal(e.to_string()))?
}

#[tauri::command]
pub async fn compile_cancel(st: St<'_>) -> R<bool> {
    Ok(st.compile.cancel())
}

#[tauri::command]
pub async fn compile_status(st: St<'_>) -> R<CompileStatus> {
    st.require_project()?;
    Ok(st.compile.status())
}

#[tauri::command]
pub async fn compile_recipes(st: St<'_>) -> R<Vec<Recipe>> {
    let out = st
        .setting_str("compile.outDir")
        .unwrap_or_else(|| ".build".into());
    Ok(crate::compile::recipes::list(&st.tex(), &out))
}

#[tauri::command]
pub async fn compile_log_read(st: St<'_>, req: CompileLogReadReq) -> R<LogText> {
    st.compile.log_text(req.job_id.as_deref())
}

#[tauri::command]
pub async fn pdf_open_existing(st: St<'_>, req: PdfOpenExistingReq) -> R<Option<PdfDocumentRef>> {
    let core = st.0.clone();
    tokio::task::spawn_blocking(move || core.open_existing_pdf(req.root_rel))
        .await
        .map_err(|e| IpcError::internal(e.to_string()))?
}
