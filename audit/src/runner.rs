// SPDX-License-Identifier: GPL-3.0-or-later
//! Exécution contrôlée d'une commande externe.
//!
//! Garanties :
//! - **liste blanche** du programme (par défaut : `cargo`). Toute autre
//!   commande est refusée ; les agents ne peuvent pas lancer arbitrairement
//!   un binaire du système.
//! - stdout+stderr archivés dans `<trace_dir>/tools/<agent>/<n>-<slug>.txt`,
//!   avec un `<n>` monotone pour éviter les collisions.
//! - horodatage et durée recueillis pour chaque run.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use time::OffsetDateTime;

use crate::{AuditError, Result, ToolOutput, trace};

/// Programme autorisés. `cargo` couvre `cargo deny`, `cargo clippy`,
/// `cargo test`, `cargo bench`, `cargo tree`. Toute extension de cette
/// liste doit être explicite.
const ALLOWED: &[&str] = &["cargo"];

pub struct RunOptions<'a> {
    pub agent: &'a str,
    pub cwd: &'a Path,
    pub trace_dir: &'a Path,
    /// Nom court pour le fichier d'archive (ex: `cargo-deny-check`).
    pub slug: &'a str,
}

/// Résultat brut d'une exécution : code de sortie, flux concaténés en texte
/// (déjà archivés sur disque), et métadonnées pour le rapport.
pub struct RunResult {
    pub tool_output: ToolOutput,
    pub stdout: String,
    pub stderr: String,
    pub status: Option<i32>,
    pub archive_path: Option<PathBuf>,
}

static SEQ: AtomicU32 = AtomicU32::new(0);

/// Lance une commande sous le contrat ci-dessus.
pub fn run(prog: &str, args: &[&str], opts: &RunOptions<'_>) -> Result<RunResult> {
    if !ALLOWED.contains(&prog) {
        return Err(AuditError::Config(format!(
            "programme refusé par la liste blanche : {prog} (autorisés : {ALLOWED:?})"
        )));
    }
    let started_at = OffsetDateTime::now_utc();
    let t0 = Instant::now();

    let out = Command::new(prog).args(args).current_dir(opts.cwd).output();
    let duration_ms = t0.elapsed().as_millis() as u64;

    let command_line = {
        let joined: Vec<String> = std::iter::once(prog.to_string())
            .chain(args.iter().map(|s| s.to_string()))
            .collect();
        joined.join(" ")
    };

    let (stdout, stderr, status, archive_rel, archive_abs) = match out {
        Ok(o) => {
            let stdout = String::from_utf8_lossy(&o.stdout).into_owned();
            let stderr = String::from_utf8_lossy(&o.stderr).into_owned();
            let (rel, abs) = archive(
                opts.trace_dir,
                opts.agent,
                opts.slug,
                &command_line,
                &stdout,
                &stderr,
                o.status.code(),
            )?;
            (stdout, stderr, o.status.code(), Some(rel), Some(abs))
        }
        Err(e) => {
            // Impossible de lancer le programme : on archive quand même l'erreur.
            let stderr = format!("échec de lancement : {e}");
            let (rel, abs) = archive(
                opts.trace_dir,
                opts.agent,
                opts.slug,
                &command_line,
                "",
                &stderr,
                None,
            )?;
            (String::new(), stderr, None, Some(rel), Some(abs))
        }
    };

    let tool_output = ToolOutput {
        command: command_line,
        exit_code: status,
        started_at: trace::iso8601(started_at),
        duration_ms,
        archive_rel: archive_rel.map(|p| p.to_string_lossy().into_owned()),
    };
    Ok(RunResult {
        tool_output,
        stdout,
        stderr,
        status,
        archive_path: archive_abs,
    })
}

/// Petit helper qui précise si l'outil existe (`<prog> --version` passe).
pub fn is_tool_available(prog: &str, subcommand: Option<&str>) -> bool {
    if !ALLOWED.contains(&prog) {
        return false;
    }
    let mut c = Command::new(prog);
    if let Some(sub) = subcommand {
        c.arg(sub);
    }
    c.arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn archive(
    trace_dir: &Path,
    agent: &str,
    slug: &str,
    command: &str,
    stdout: &str,
    stderr: &str,
    status: Option<i32>,
) -> Result<(PathBuf, PathBuf)> {
    let dir = trace_dir.join("tools").join(agent);
    std::fs::create_dir_all(&dir).map_err(AuditError::Io)?;
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let fname = format!("{n:03}-{slug}.txt");
    let abs = dir.join(&fname);
    let rel = PathBuf::from("tools").join(agent).join(&fname);
    let body = format!(
        "# commande : {command}\n# exit : {}\n\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
        status
            .map(|c| c.to_string())
            .unwrap_or_else(|| "<aucun>".into())
    );
    std::fs::write(&abs, body).map_err(AuditError::Io)?;
    Ok((rel, abs))
}
