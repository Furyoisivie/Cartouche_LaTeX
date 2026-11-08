// SPDX-License-Identifier: GPL-3.0-or-later
//! Confiance par dossier (PRJ-06) : `trust.json` dans la configuration utilisateur.

use std::collections::BTreeMap;
use std::path::Path;

use crate::ipc::types::{TrustReason, TrustState};

pub fn key(dir: &Path) -> String {
    let s = crate::files::paths::display_abs(dir);
    if cfg!(windows) { s.to_lowercase() } else { s }
}

pub fn load(path: &Path) -> BTreeMap<String, TrustState> {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<BTreeMap<String, TrustState>>(&b).ok())
        .unwrap_or_default()
}

pub fn save(path: &Path, m: &BTreeMap<String, TrustState>) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let text = serde_json::to_string_pretty(m).unwrap_or_else(|_| "{}".into()) + "\n";
    crate::files::atomic::write_atomic(path, text.as_bytes())
}

/// Raisons de demander la confiance : `latexmkrc` présent, commentaire magique `shell-escape`, ou
/// réglages de projet capables de faire exécuter des commandes.
pub fn reasons(
    files: &[String],
    magic_shell_escape: bool,
    project_settings: bool,
) -> Vec<TrustReason> {
    let mut r = Vec::new();
    if files.iter().any(|f| {
        let base = f.rsplit('/').next().unwrap_or(f);
        base == "latexmkrc" || base == ".latexmkrc"
    }) {
        r.push(TrustReason::Latexmkrc);
    }
    if magic_shell_escape {
        r.push(TrustReason::ShellEscape);
    }
    if project_settings {
        r.push(TrustReason::ProjectSettings);
    }
    r
}

/// État effectif : choix mémorisé, sinon `unknown` s'il y a des raisons, sinon `trusted`.
pub fn effective(stored: Option<TrustState>, reasons: &[TrustReason]) -> TrustState {
    match stored {
        Some(s) => s,
        None if reasons.is_empty() => TrustState::Trusted,
        None => TrustState::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasons_and_effective_state() {
        assert!(reasons(&["main.tex".into()], false, false).is_empty());
        assert_eq!(
            reasons(&["sub/.latexmkrc".into()], true, true),
            vec![
                TrustReason::Latexmkrc,
                TrustReason::ShellEscape,
                TrustReason::ProjectSettings
            ]
        );
        assert_eq!(effective(None, &[]), TrustState::Trusted);
        assert_eq!(
            effective(None, &[TrustReason::ProjectSettings]),
            TrustState::Unknown
        );
        assert_eq!(
            effective(Some(TrustState::Restricted), &[]),
            TrustState::Restricted
        );
    }
}
