// SPDX-License-Identifier: GPL-3.0-or-later
//! Vérification indépendante des propositions au niveau 3 (Palier 3, tranche H).
//!
//! Règle d'or : **aucune correction sans vérification technique indépendante**.
//! Chaque `Proposal` est évaluée dans un **worktree Git temporaire** (le
//! dépôt de travail de l'utilisateur n'est jamais modifié) :
//!
//! 1. Création d'un worktree détaché sur `HEAD` (`git worktree add --detach`).
//! 2. Application du patch unifié via `git apply --whitespace=nowarn -`.
//! 3. Exécution de la `Verification` déclarée :
//!    - `CommandExit` passe obligatoirement par `runner::run` (liste blanche) ;
//!    - `AgentCrossCheck` relance l'agent nommé au N1 sur le worktree patché et
//!      vérifie l'absence de finding `Error`/`Critical`.
//! 4. Nettoyage systématique du worktree via `Drop` (`git worktree remove
//!    --force` + `prune`).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::runner::{self, RunOptions};
use crate::{Agent, AuditContext, Level, Proposal, Severity, Verification};

static WT_SEQ: AtomicU64 = AtomicU64::new(0);

/// Worktree Git temporaire détruit automatiquement à la sortie de portée.
struct TempWorktree {
    repo: PathBuf,
    path: PathBuf,
}

impl TempWorktree {
    fn create(repo: &Path) -> std::result::Result<Self, String> {
        let seq = WT_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("cartouche-audit-wt-{pid}-{seq}"));
        if path.exists() {
            let _ = std::fs::remove_dir_all(&path);
        }

        let out = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["worktree", "add", "--detach"])
            .arg(&path)
            .arg("HEAD")
            .output()
            .map_err(|e| format!("lancement de git worktree impossible : {e}"))?;

        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(format!("git worktree add a échoué : {stderr}"));
        }

        Ok(Self {
            repo: repo.to_path_buf(),
            path,
        })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempWorktree {
    fn drop(&mut self) {
        let _ = Command::new("git")
            .arg("-C")
            .arg(&self.repo)
            .args(["worktree", "remove", "--force"])
            .arg(&self.path)
            .output();
        if self.path.exists() {
            let _ = std::fs::remove_dir_all(&self.path);
        }
        let _ = Command::new("git")
            .arg("-C")
            .arg(&self.repo)
            .args(["worktree", "prune"])
            .output();
    }
}

/// Applique un patch unifié sur `wt_path` via `git apply`.
fn apply_diff(wt_path: &Path, diff: &str) -> std::result::Result<(), String> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(wt_path)
        .args(["apply", "--whitespace=nowarn", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("lancement de git apply impossible : {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(diff.as_bytes())
            .map_err(|e| format!("écriture du diff sur stdin de git apply : {e}"))?;
    }

    let out = child
        .wait_with_output()
        .map_err(|e| format!("attente de git apply : {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("git apply a échoué : {stderr}"));
    }
    Ok(())
}

/// Vérifie une proposition dans un worktree temporaire isolé et renseigne
/// `proposal.verified` (`Some(true)` ou `Some(false)`) ainsi que
/// `proposal.rejection_reason` en cas de rejet.
pub fn verify_proposal(proposal: &mut Proposal, agents: &[Arc<dyn Agent>], ctx: &AuditContext) {
    if proposal.diff.trim().is_empty() {
        reject(proposal, "Diff vide : aucune modification à vérifier.");
        return;
    }

    let wt = match TempWorktree::create(&ctx.repo) {
        Ok(w) => w,
        Err(reason) => {
            reject(proposal, reason);
            return;
        }
    };

    if let Err(reason) = apply_diff(wt.path(), &proposal.diff) {
        reject(proposal, reason);
        return;
    }

    match &proposal.verification {
        Verification::CommandExit { command, args } => {
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let slug = format!("verify-{}", slugify(&proposal.finding_id));
            let opts = RunOptions {
                agent: "verify",
                cwd: wt.path(),
                trace_dir: &ctx.trace_dir,
                slug: &slug,
            };
            match runner::run(command, &arg_refs, &opts) {
                Ok(res) if res.status == Some(0) => {
                    proposal.verified = Some(true);
                    proposal.rejection_reason = None;
                }
                Ok(res) => {
                    reject(
                        proposal,
                        format!(
                            "La commande `{}` a quitté avec le code {:?}.",
                            res.tool_output.command, res.status
                        ),
                    );
                }
                Err(e) => {
                    reject(
                        proposal,
                        format!("Exécution de la vérification refusée ou impossible : {e}"),
                    );
                }
            }
        }
        Verification::AgentCrossCheck { agent } => {
            let Some(target) = agents.iter().find(|a| a.name() == agent) else {
                reject(
                    proposal,
                    format!("Agent de contre-vérification `{agent}` introuvable dans ce run."),
                );
                return;
            };
            let wt_ctx = AuditContext {
                repo: wt.path().to_path_buf(),
                level: Level::Passive,
                trace_dir: ctx.trace_dir.clone(),
                kb_path: ctx.kb_path.clone(),
                llm: None,
            };
            let report = target.run_level_1(&wt_ctx);
            let blockers: Vec<&str> = report
                .findings
                .iter()
                .filter(|f| matches!(f.severity, Severity::Error | Severity::Critical))
                .map(|f| f.id.as_str())
                .collect();
            if blockers.is_empty() {
                proposal.verified = Some(true);
                proposal.rejection_reason = None;
            } else {
                reject(
                    proposal,
                    format!(
                        "Contre-vérification par `{agent}` en échec ({} finding(s) bloquant(s) : {}).",
                        blockers.len(),
                        blockers.join(", ")
                    ),
                );
            }
        }
    }
}

fn reject(proposal: &mut Proposal, reason: impl Into<String>) {
    proposal.verified = Some(false);
    proposal.rejection_reason = Some(reason.into());
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "proposal".into()
    } else {
        trimmed.chars().take(40).collect()
    }
}
