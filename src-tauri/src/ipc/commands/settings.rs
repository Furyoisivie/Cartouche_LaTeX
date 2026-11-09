// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes 11 à 18 : réglages, raccourcis, espace de travail.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FilePath};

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

/// Dialogue natif ouvert par le cœur (M-1 de la revue) : le webview ne choisit jamais le chemin lu
/// ou écrit, il ne peut donc ni lire ni écraser un fichier arbitraire. Le rappel du plugin est
/// relayé par un canal : la tâche asynchrone attend sans bloquer le runtime.
async fn json_dialog(window: &WebviewWindow, save: bool) -> R<Option<PathBuf>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let d = window
        .dialog()
        .file()
        .set_parent(window)
        .add_filter("JSON", &["json"]);
    let done = move |p: Option<FilePath>| {
        let _ = tx.send(p);
    };
    if save {
        d.set_file_name("keybindings.json").save_file(done);
    } else {
        d.pick_file(done);
    }
    let Some(p) = rx.await.ok().flatten() else {
        return Ok(None);
    };
    let p = p
        .into_path()
        .map_err(|e| IpcError::internal(format!("Chemin choisi illisible : {e}")))?;
    require_json_ext(&p)?;
    Ok(Some(p))
}

/// Défense en profondeur : seul un fichier `.json` est lu ou écrit, même si le dialogue a laissé
/// passer un autre nom (le compléter en silence écraserait un fichier que l'utilisateur n'a pas
/// confirmé).
pub fn require_json_ext(p: &Path) -> R<()> {
    if p.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    {
        Ok(())
    } else {
        Err(IpcError::invalid(
            "Le fichier de raccourcis doit porter l'extension .json.",
        ))
    }
}

/// Importe le fichier choisi dans le dialogue natif ; `null` si l'utilisateur annule.
#[tauri::command]
pub async fn keybindings_import(window: WebviewWindow, st: St<'_>) -> R<Option<KeybindingsFile>> {
    let Some(path) = json_dialog(&window, false).await? else {
        return Ok(None);
    };
    let f = keybindings::import(&path)?;
    keybindings::save(&st.dirs.keybindings(), &f)?;
    *st.keybindings.lock() = f.clone();
    Ok(Some(f))
}

/// Exporte vers le fichier choisi dans le dialogue natif (qui confirme lui-même l'écrasement) ;
/// renvoie le chemin écrit, `null` si l'utilisateur annule.
#[tauri::command]
pub async fn keybindings_export(window: WebviewWindow, st: St<'_>) -> R<Option<AbsPath>> {
    let Some(path) = json_dialog(&window, true).await? else {
        return Ok(None);
    };
    let f = st.keybindings.lock().clone();
    keybindings::save(&path, &f)?;
    Ok(Some(path.to_string_lossy().into_owned()))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keybindings_file_must_be_json() {
        assert!(require_json_ext(Path::new("a/keybindings.json")).is_ok());
        assert!(require_json_ext(Path::new("a/k.JSON")).is_ok());
        for p in ["a/k", "a/k.txt", "a/.bashrc", "a/k.json.exe"] {
            assert!(require_json_ext(Path::new(p)).is_err(), "{p}");
        }
    }
}
