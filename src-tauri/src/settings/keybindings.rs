// SPDX-License-Identifier: GPL-3.0-or-later
//! Fichier des raccourcis (`keybindings.json`) : validation, import, export.

use std::path::Path;

use regex::Regex;

use crate::files::atomic::write_atomic;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::types::KeybindingsFile;

/// Format 3.4.4 : `Ctrl+Alt+Shift+Meta` dans cet ordre puis `KeyboardEvent.code`,
/// accords séparés par une espace.
pub fn valid_key(key: &str) -> bool {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^(Ctrl\+)?(Alt\+)?(Shift\+)?(Meta\+)?[A-Z][A-Za-z0-9]*$").unwrap()
    });
    let parts: Vec<&str> = key.split(' ').collect();
    !parts.is_empty() && parts.len() <= 2 && parts.iter().all(|p| re.is_match(p))
}

pub fn validate(f: &KeybindingsFile) -> Result<(), IpcError> {
    if f.version != 1 {
        return Err(IpcError::invalid(format!(
            "Version de fichier de raccourcis non prise en charge : {}.",
            f.version
        )));
    }
    for (i, o) in f.overrides.iter().enumerate() {
        if o.command.trim().is_empty() {
            return Err(IpcError::invalid(format!(
                "Entrée {} : commande vide.",
                i + 1
            )));
        }
        if let Some(k) = &o.key
            && !valid_key(k)
        {
            return Err(IpcError::invalid(format!(
                "Entrée {} : combinaison « {k} » invalide.",
                i + 1
            )));
        }
    }
    Ok(())
}

pub fn load(path: &Path) -> KeybindingsFile {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<KeybindingsFile>(&b).ok())
        .filter(|f| validate(f).is_ok())
        .unwrap_or_default()
}

pub fn save(path: &Path, f: &KeybindingsFile) -> Result<(), IpcError> {
    validate(f)?;
    let text = serde_json::to_string_pretty(f)
        .map_err(|e| IpcError::internal(format!("Écriture des raccourcis impossible : {e}")))?
        + "\n";
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    write_atomic(path, text.as_bytes())
        .map_err(|e| IpcError::io(&e, "Enregistrement des raccourcis impossible"))
}

pub fn import(path: &Path) -> Result<KeybindingsFile, IpcError> {
    let bytes = std::fs::read(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => IpcError::not_found("Fichier de raccourcis"),
        _ => IpcError::io(&e, "Lecture du fichier de raccourcis impossible"),
    })?;
    let f: KeybindingsFile = serde_json::from_slice(&bytes).map_err(|e| {
        IpcError::new(
            ErrorCode::InvalidArgument,
            format!("Fichier de raccourcis invalide : {e}."),
        )
    })?;
    validate(&f)?;
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::types::{KeyScope, KeybindingOverride};

    #[test]
    fn key_format() {
        for k in [
            "Ctrl+Shift+KeyP",
            "Ctrl+Backquote",
            "Ctrl+KeyM Ctrl+KeyA",
            "F5",
            "Alt+Shift+ArrowUp",
        ] {
            assert!(valid_key(k), "{k}");
        }
        for k in ["Shift+Ctrl+KeyP", "ctrl+KeyP", "Ctrl+", "", "a b c"] {
            assert!(!valid_key(k), "{k}");
        }
    }

    #[test]
    fn import_export() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("k.json");
        let f = KeybindingsFile {
            version: 1,
            profile: crate::ipc::types::KeyboardProfile::Vscode,
            overrides: vec![KeybindingOverride {
                command: "compile.build".into(),
                key: Some("Ctrl+KeyB".into()),
                when: Some(KeyScope::Global),
            }],
        };
        save(&p, &f).unwrap();
        assert_eq!(import(&p).unwrap(), f);
        std::fs::write(&p, r#"{"version":1,"profile":"texstudio","overrides":[{"command":"x","key":"Nope+","when":null}]}"#).unwrap();
        assert_eq!(import(&p).unwrap_err().code, ErrorCode::InvalidArgument);
        assert_eq!(
            import(&d.path().join("absent.json")).unwrap_err().code,
            ErrorCode::NotFound
        );
    }
}
