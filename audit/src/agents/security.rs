// SPDX-License-Identifier: GPL-3.0-or-later
//! Agent sécurité (Palier 3, tranche B). N1 : `cargo deny check`
//! (advisories RustSec, bans, licences, sources). Chaque avis émis par
//! cargo-deny devient un `Finding`. Pas d'appel LLM ici.
//!
//! Dégradation douce : si `cargo-deny` n'est pas installé, l'agent émet
//! un unique finding Info qui indique comment l'installer, sans échouer.

use std::time::Instant;

use crate::runner::{self, RunOptions, RunResult};
use crate::{Agent, AgentReport, AuditContext, Finding, Severity};

pub struct SecurityAgent;

impl SecurityAgent {
    const NAME: &'static str = "security";
}

impl Agent for SecurityAgent {
    fn name(&self) -> &str {
        Self::NAME
    }

    fn run_level_1(&self, ctx: &AuditContext) -> AgentReport {
        let t0 = Instant::now();
        let mut report = AgentReport {
            agent: Self::NAME.to_string(),
            findings: Vec::new(),
            tool_outputs: Vec::new(),
            reasoning: None,
            duration_ms: 0,
        };

        if !runner::is_tool_available("cargo", Some("deny")) {
            report.findings.push(Finding {
                id: "security/tool/missing".into(),
                severity: Severity::Info,
                category: "security".into(),
                summary: "cargo-deny n'est pas installé localement.".into(),
                detail: "Installer avec `cargo install cargo-deny --locked`. La CI l'installe \
automatiquement via l'action EmbarkStudios/cargo-deny-action."
                    .into(),
                source_tool: "runner".into(),
                location: None,
            });
            report.duration_ms = t0.elapsed().as_millis() as u64;
            return report;
        }

        let opts = RunOptions {
            agent: Self::NAME,
            cwd: &ctx.repo,
            trace_dir: &ctx.trace_dir,
            slug: "cargo-deny-check",
        };
        let result = match runner::run("cargo", &["deny", "check"], &opts) {
            Ok(r) => r,
            Err(e) => {
                report.findings.push(Finding {
                    id: "security/runner/error".into(),
                    severity: Severity::Error,
                    category: "security".into(),
                    summary: "Lancement de cargo-deny impossible.".into(),
                    detail: format!("{e}"),
                    source_tool: "runner".into(),
                    location: None,
                });
                report.duration_ms = t0.elapsed().as_millis() as u64;
                return report;
            }
        };

        report.tool_outputs.push(result.tool_output.clone());
        report.findings.extend(parse_deny(&result));

        report.duration_ms = t0.elapsed().as_millis() as u64;
        report
    }
}

/// Parse la sortie texte de cargo-deny : les lignes commençant par
/// `error[`, `warning[`, `note[` portent un code et un message. Tolérant au
/// bruit : les lignes non reconnues sont ignorées.
///
/// Exemple attendu :
///
/// ```text
/// error[RUSTSEC-2024-0370]: proc-macro-error is unmaintained
///   = labels: proc-macro-error 1.0.4
///     ...
/// ```
fn parse_deny(result: &RunResult) -> Vec<Finding> {
    let mut out = Vec::new();
    // cargo-deny écrit ses diagnostics sur stderr (ariadne). Au cas où une
    // version plus récente les émette sur stdout, on scanne les deux.
    for line in result.stderr.lines().chain(result.stdout.lines()) {
        let line = line.trim_end();
        if let Some(rest) = line.strip_prefix("error[") {
            out.push(make_finding(Severity::Error, rest));
        } else if let Some(rest) = line.strip_prefix("warning[") {
            out.push(make_finding(Severity::Warning, rest));
        } else if let Some(rest) = line.strip_prefix("note[") {
            out.push(make_finding(Severity::Info, rest));
        }
    }
    // Si cargo-deny a quitté non-zéro mais que la sortie n'a produit aucun
    // finding reconnu, on crée un finding générique pour ne pas perdre le
    // signal.
    if out.is_empty()
        && result.status.is_some_and(|c| c != 0)
    {
        out.push(Finding {
            id: "security/cargo-deny/nonzero".into(),
            severity: Severity::Error,
            category: "security".into(),
            summary: format!(
                "cargo-deny a quitté avec le code {}.",
                result.status.unwrap_or_default()
            ),
            detail: result.stderr.clone(),
            source_tool: "cargo-deny".into(),
            location: None,
        });
    }
    out
}

fn make_finding(severity: Severity, line_after_prefix: &str) -> Finding {
    // Forme attendue : `CODE]: message`.
    let (code, message) = match line_after_prefix.split_once("]:") {
        Some((c, m)) => (c.trim().to_string(), m.trim().to_string()),
        None => (
            "UNKNOWN".into(),
            line_after_prefix.trim().trim_end_matches(']').to_string(),
        ),
    };
    let id = format!("security/cargo-deny/{code}");
    Finding {
        id,
        severity,
        category: "security".into(),
        summary: message.clone(),
        detail: message,
        source_tool: "cargo-deny".into(),
        location: None,
    }
}
