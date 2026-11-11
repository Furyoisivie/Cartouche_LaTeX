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
