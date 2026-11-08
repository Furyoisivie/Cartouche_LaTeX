// SPDX-License-Identifier: GPL-3.0-or-later
//! État d'UI par projet (`.cartouche/workspace.json`, commandes 17 et 18).

use std::path::Path;

use crate::ipc::error::{ErrorCode, IpcError};

pub const MAX_BYTES: usize = 1024 * 1024;

/// Crée `.cartouche/` et son `.gitignore` si besoin (3.6).
pub fn ensure_cartouche_dir(project: &Path) -> std::io::Result<std::path::PathBuf> {
    let d = project.join(".cartouche");
    if !d.exists() {
        std::fs::create_dir_all(&d)?;
    }
    let gi = d.join(".gitignore");
    if !gi.exists() {
        crate::files::atomic::write_atomic(&gi, b"workspace.json\nchats/\n")?;
    }
    Ok(d)
}

pub fn read(project: &Path) -> Option<serde_json::Value> {
    let b = std::fs::read(project.join(".cartouche").join("workspace.json")).ok()?;
    serde_json::from_slice(&b).ok()
}

pub fn write(project: &Path, v: &serde_json::Value) -> Result<(), IpcError> {
    let text = serde_json::to_vec(v).map_err(|e| IpcError::invalid(e.to_string()))?;
    if text.len() > MAX_BYTES {
        return Err(IpcError::new(
            ErrorCode::TooLarge,
            "L'état de l'espace de travail dépasse 1 Mio.",
        ));
    }
    if !v.get("version").is_some_and(|x| x.is_number()) {
        return Err(IpcError::invalid("WorkspaceBlob.version manquant."));
    }
    let d = ensure_cartouche_dir(project)
        .map_err(|e| IpcError::io(&e, "Création de .cartouche impossible"))?;
    crate::files::atomic::write_atomic(&d.join("workspace.json"), &text)
        .map_err(|e| IpcError::io(&e, "Enregistrement de l'espace de travail impossible"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_limits() {
        let d = tempfile::tempdir().unwrap();
        assert!(read(d.path()).is_none());
        write(
            d.path(),
            &serde_json::json!({"version": 1, "tabs": ["a.tex"]}),
        )
        .unwrap();
        assert_eq!(read(d.path()).unwrap()["tabs"][0], "a.tex");
        assert_eq!(
            std::fs::read_to_string(d.path().join(".cartouche/.gitignore")).unwrap(),
            "workspace.json\nchats/\n"
        );
        let big = serde_json::json!({"version": 1, "x": "a".repeat(MAX_BYTES)});
        assert_eq!(write(d.path(), &big).unwrap_err().code, ErrorCode::TooLarge);
    }
}
