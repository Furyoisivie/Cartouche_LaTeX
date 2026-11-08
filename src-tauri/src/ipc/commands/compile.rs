// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes 37 à 42 : compilation, journal, PDF existant ; 65 : PDF dans la visionneuse externe.

use tauri::AppHandle;

use super::St;
use crate::ipc::error::R;
use crate::ipc::types::*;

#[tauri::command]
pub async fn compile_start(_app: AppHandle, st: St<'_>, req: CompileStartReq) -> R<CompileAck> {
    let core = st.0.clone();
    tokio::task::spawn_blocking(move || core.compile.start(&req))
        .await
        .map_err(|e| crate::ipc::error::IpcError::task(&e))?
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
        .map_err(|e| crate::ipc::error::IpcError::task(&e))?
}

/// Commande 65 (ajout, I-1 de la revue) : ouvre dans la visionneuse par défaut le dernier PDF
/// produit pour le projet ouvert. Le chemin est celui que le cœur connaît : le webview ne fournit
/// aucun chemin, ce qui évite d'accorder au plugin opener une portée de fichiers.
#[tauri::command]
pub async fn pdf_open_external(st: St<'_>) -> R<()> {
    let p = st.require_project()?;
    let pdf =
        st.compile.status().last_success_pdf.ok_or_else(|| {
            crate::ipc::error::IpcError::not_found("Aucun PDF compilé".to_string())
        })?;
    let path = std::path::PathBuf::from(&pdf.pdf_abs);
    // Le PDF doit être dans le dossier du projet (y compris le dossier de sortie).
    if crate::files::paths::to_rel(&p.dir, &path).is_none() || !path.is_file() {
        return Err(crate::ipc::error::IpcError::not_found(format!(
            "« {} »",
            pdf.pdf_abs
        )));
    }
    tauri_plugin_opener::open_path(&path, None::<&str>).map_err(|e| {
        crate::ipc::error::IpcError::new(
            crate::ipc::error::ErrorCode::SpawnFailed,
            format!("Ouverture du PDF impossible : {e}"),
        )
    })
}
