// SPDX-License-Identifier: GPL-3.0-or-later
//! Dossier de trace : un sous-dossier horodaté sous `<repo>/.audit/` qui
//! reçoit `run.json`, `report.md` et un sous-dossier `tools/<agent>/`.

use std::path::{Path, PathBuf};
use time::{OffsetDateTime, format_description::well_known::Iso8601};

use crate::{AuditError, Result};

pub fn default_run_dir(repo: &Path) -> Result<PathBuf> {
    let stamp = run_stamp();
    let d = repo.join(".audit").join(stamp);
    std::fs::create_dir_all(&d).map_err(AuditError::Io)?;
    Ok(d)
}

/// Horodatage safe pour un nom de dossier : `YYYY-MM-DDTHH-MM-SSZ`.
fn run_stamp() -> String {
    let now = OffsetDateTime::now_utc();
    // `Iso8601` produit des `:` qui ne passent pas sous Windows ; on
    // normalise. On garde la précision seconde, suffisante pour éviter les
    // collisions humaines.
    now.format(&Iso8601::DEFAULT)
        .unwrap_or_else(|_| "unknown".into())
        .replace(':', "-")
        // Tronque les fractions de seconde pour garder un nom court.
        .split_once('.')
        .map(|(head, _)| format!("{head}Z"))
        .unwrap_or_else(|| "unknown".into())
}

/// ISO-8601 UTC d'une date connue, utilisé pour horodater les ToolOutputs.
pub fn iso8601(ts: OffsetDateTime) -> String {
    ts.format(&Iso8601::DEFAULT)
        .unwrap_or_else(|_| "unknown".into())
}

/// Horodatage ISO-8601 UTC courant.
pub fn now_iso8601() -> String {
    iso8601(OffsetDateTime::now_utc())
}

/// Met à jour `<repo>/.audit/latest` vers `trace_dir` quand le dossier de trace
/// vit sous `<repo>/.audit/`.
///
/// Sur Windows sans Mode Développeur ni privilèges administrateur, la création
/// d'un lien symbolique échoue (`ERROR_PRIVILEGE_NOT_HELD`) : on dégrade
/// proprement en écrivant `.audit/latest.txt` contenant le nom du dossier.
pub fn update_latest_link(repo: &Path, trace_dir: &Path) {
    let audit_root = repo.join(".audit");
    let Some(parent) = trace_dir.parent() else {
        return;
    };
    let same_parent = match (
        std::fs::canonicalize(parent),
        std::fs::canonicalize(&audit_root),
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => parent == audit_root,
    };
    if !same_parent {
        return;
    }
    let Some(run_name) = trace_dir.file_name() else {
        return;
    };
    let latest = audit_root.join("latest");
    // Supprime l'ancien lien symbolique (ou fichier) sans jamais toucher au dossier cible.
    if let Ok(meta) = std::fs::symlink_metadata(&latest) {
        if meta.file_type().is_symlink() {
            #[cfg(windows)]
            let _ = std::fs::remove_dir(&latest).or_else(|_| std::fs::remove_file(&latest));
            #[cfg(not(windows))]
            let _ = std::fs::remove_file(&latest);
        } else {
            return;
        }
    }

    #[cfg(unix)]
    let link_res = std::os::unix::fs::symlink(run_name, &latest);
    #[cfg(windows)]
    let link_res = std::os::windows::fs::symlink_dir(run_name, &latest);

    if let Err(e) = link_res {
        tracing::debug!(error = %e, "lien symbolique .audit/latest indisponible ; repli sur latest.txt");
        let _ = std::fs::write(
            audit_root.join("latest.txt"),
            format!("{}\n", run_name.to_string_lossy()),
        );
    }
}
