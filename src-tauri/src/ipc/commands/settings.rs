// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes 11 à 18 : réglages, raccourcis, espace de travail.

use std::path::PathBuf;

use tauri::AppHandle;

use super::St;
use crate::ipc::error::{IpcError, R};
use crate::ipc::events;
use crate::ipc::types::*;
use crate::settings::keybindings;
use crate::state::Core;

#[tauri::command]
pub async fn settings_get(st: St<'_>) -> R<SettingsSnapshot> {
    Ok(st.settings.lock().snapshot())
}

pub fn apply_settings(
    core: &Core,
    scope: SettingsScope,
    patch: serde_json::Map<String, serde_json::Value>,
) -> R<SettingsSnapshot> {
    if scope == SettingsScope::Project {
        let p = core.require_project()?;
        crate::project::workspace::ensure_cartouche_dir(&p.dir)
            .map_err(|e| IpcError::io(&e, "Création de .cartouche impossible"))?;
    }
    let changed = core.settings.lock().apply_patch(scope, &patch)?;
    let snap = core.settings.lock().snapshot();
    if !changed.is_empty() {
        core.notify.simple(
            NotificationLevel::Info,
            NotificationSource::App,
            &format!(
                "Préréglage {} appliqué : {} réglages modifiés",
                if snap
                    .effective
                    .get("performance.preset")
                    .and_then(|v| v.as_str())
                    == Some("desktop")
                {
                    "Bureau"
                } else {
                    "Portable"
                },
                changed.len()
            ),
            Some(changed.join(", ")),
        );
    }
    // Hôte Ollama et activation de l'IA.
    if patch.keys().any(|k| k.starts_with("ai.")) {
        core.ollama.configure(
            snap.effective
                .get("ai.ollamaHost")
                .and_then(|v| v.as_str())
                .unwrap_or(""),
            snap.effective
                .get("ai.enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true),
        );
    }
    // Recette, dossier de sortie : racine recalculée.
    if patch
        .keys()
        .any(|k| k.starts_with("compile.") || k == "files.exclude")
        && let Some(p) = core.project()
    {
        core.refresh_root(&p, true);
    }
    core.emitter.emit(events::SETTINGS_CHANGED, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn settings_set(_app: AppHandle, st: St<'_>, req: SettingsSetReq) -> R<SettingsSnapshot> {
    apply_settings(&st, req.scope, req.patch)
}

#[tauri::command]
pub async fn keybindings_get(st: St<'_>) -> R<KeybindingsFile> {
    Ok(st.keybindings.lock().clone())
}

#[tauri::command]
pub async fn keybindings_set(st: St<'_>, req: KeybindingsFile) -> R<()> {
    keybindings::save(&st.dirs.keybindings(), &req)?;
    *st.keybindings.lock() = req;
    Ok(())
}

#[tauri::command]
pub async fn keybindings_import(st: St<'_>, req: PathReq) -> R<KeybindingsFile> {
    let f = keybindings::import(&PathBuf::from(&req.path))?;
    keybindings::save(&st.dirs.keybindings(), &f)?;
    *st.keybindings.lock() = f.clone();
    Ok(f)
}

#[tauri::command]
pub async fn keybindings_export(st: St<'_>, req: PathReq) -> R<()> {
    let f = st.keybindings.lock().clone();
    keybindings::save(&PathBuf::from(&req.path), &f)
}

#[tauri::command]
pub async fn workspace_get(st: St<'_>) -> R<Option<serde_json::Value>> {
    let p = st.require_project()?;
    Ok(crate::project::workspace::read(&p.dir))
}

#[tauri::command]
pub async fn workspace_set(st: St<'_>, req: serde_json::Value) -> R<()> {
    let p = st.require_project()?;
    crate::project::workspace::write(&p.dir, &req)
}
