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
            started_at: crate::trace::now_iso8601(),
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

    fn refine_level_2(&self, prev: AgentReport, ctx: &AuditContext) -> AgentReport {
        crate::llm::refine_report(prev, ctx)
    }
}

/// Parse la sortie texte de cargo-deny. Chaque diagnostic commence par une
/// ligne `error[CODE]: message`, `warning[CODE]: message` ou
/// `note[CODE]: message`, suivie d'un bloc indenté (cadre ariadne) jusqu'au
/// diagnostic suivant ou à une ligne vide hors cadre. Tolérant au bruit.
///
/// Deux formes de `CODE` existent selon la version de cargo-deny :
///
/// ```text
/// error[RUSTSEC-2024-0370]: proc-macro-error is unmaintained      (anciennes)
/// error[vulnerability]: `libsqlite3-sys` via C SQLite CVE-...     (0.20+)
///     ├ ID: RUSTSEC-2026-0459
///     ├ Solution: Upgrade to >=0.39.0 (try `cargo update -p libsqlite3-sys`)
/// ```
///
/// Quand le bloc porte une ligne `ID:`, elle sert d'identifiant stable
/// (sinon deux vulnérabilités distinctes partageraient l'id
/// `security/cargo-deny/vulnerability`). Le bloc complet va dans `detail`,
/// la ligne `Solution:` est ajoutée au résumé.
fn parse_deny(result: &RunResult) -> Vec<Finding> {
    // cargo-deny écrit ses diagnostics sur stderr (ariadne). Au cas où une
    // version plus récente les émette sur stdout, on scanne les deux.
    let mut out = parse_deny_text(&result.stderr);
    out.extend(parse_deny_text(&result.stdout));

    // Si cargo-deny a quitté non-zéro mais que la sortie n'a produit aucun
    // finding reconnu, on crée un finding générique pour ne pas perdre le
    // signal.
    if out.is_empty() && result.status.is_some_and(|c| c != 0) {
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

struct Pending {
    severity: Severity,
    code: String,
    message: String,
    block: Vec<String>,
}

pub(crate) fn parse_deny_text(text: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut cur: Option<Pending> = None;

    for line in text.lines() {
        let line = line.trim_end();
        let head = [
            ("error[", Severity::Error),
            ("warning[", Severity::Warning),
            ("note[", Severity::Info),
        ]
        .into_iter()
        .find_map(|(prefix, sev)| line.strip_prefix(prefix).map(|rest| (sev, rest)));
        if let Some((severity, rest)) = head {
            if let Some(p) = cur.take() {
                out.push(finish(p));
            }
            let (code, message) = match rest.split_once("]:") {
                Some((c, m)) => (c.trim().to_string(), m.trim().to_string()),
                None => (
                    "UNKNOWN".into(),
                    rest.trim().trim_end_matches(']').to_string(),
                ),
            };
            cur = Some(Pending {
                severity,
                code,
                message,
                block: Vec::new(),
            });
        } else if let Some(p) = cur.as_mut() {
            // Le bloc d'un diagnostic est indenté, sauf les lignes de
            // gouttière ariadne (`216 │ ...`) qui commencent par un numéro.
            // Toute autre ligne non vide (ex. `advisories FAILED, ...`) le clôt.
            let gutter = line
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .starts_with(" │");
            if line.is_empty() || line.starts_with(' ') || gutter {
                p.block.push(line.to_string());
            } else {
                out.push(finish(cur.take().unwrap()));
            }
        }
    }
    if let Some(p) = cur.take() {
        out.push(finish(p));
    }
    out
}

fn finish(p: Pending) -> Finding {
    let field = |name: &str| -> Option<String> {
        p.block.iter().find_map(|l| {
            let t = l
                .trim_start()
                .trim_start_matches(['├', '└', '│', '='])
                .trim_start();
            t.strip_prefix(name)
                .map(|v| v.trim_start_matches(':').trim().to_string())
        })
    };
    let key = field("ID").unwrap_or_else(|| p.code.clone());
    let summary = match field("Solution") {
        Some(sol) => format!("{} — {sol}", p.message),
        None => p.message.clone(),
    };
    let block = p.block.join("\n").trim_matches('\n').to_string();
    let detail = if block.is_empty() {
        p.message.clone()
    } else {
        format!("{}\n{block}", p.message)
    };
    Finding {
        id: format!("security/cargo-deny/{key}"),
        severity: p.severity,
        category: "security".into(),
        summary,
        detail,
        source_tool: "cargo-deny".into(),
        location: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    // Extrait réel de cargo-deny 0.20.2 (2026-11-11), abrégé.
    const DENY_020: &str = "error[vulnerability]: `libsqlite3-sys` via C SQLite CVE-2026-119375
    ┌─ D:/Document/Cartouche_LaTeX/Cargo.lock:216:1
    │
216 │ libsqlite3-sys 0.35.0 registry+https://github.com/rust-lang/crates.io-index
    │ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ security vulnerability detected
    │
    ├ ID: RUSTSEC-2026-0459
    ├ Advisory: https://rustsec.org/advisories/RUSTSEC-2026-0459
    ├ Solution: Upgrade to >=0.39.0 (try `cargo update -p libsqlite3-sys`)
    ├ libsqlite3-sys v0.35.0
      └── rusqlite v0.37.0

warning[unmaintained]: `foo` is unmaintained
    ├ ID: RUSTSEC-2025-0001

advisories FAILED, bans ok, licenses ok, sources ok
";

    #[test]
    fn deny_020_uses_advisory_id_and_keeps_block() {
        let f = parse_deny_text(DENY_020);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].id, "security/cargo-deny/RUSTSEC-2026-0459");
        assert_eq!(f[0].severity, Severity::Error);
        assert_eq!(
            f[0].summary,
            "`libsqlite3-sys` via C SQLite CVE-2026-119375 — Upgrade to >=0.39.0 (try `cargo update -p libsqlite3-sys`)"
        );
        assert!(f[0].detail.contains("rusqlite v0.37.0"));
        assert_eq!(f[1].id, "security/cargo-deny/RUSTSEC-2025-0001");
        assert_eq!(f[1].severity, Severity::Warning);
        assert!(!f[1].detail.contains("advisories FAILED"));
    }

    #[test]
    fn legacy_code_in_brackets_is_still_the_id() {
        let f = parse_deny_text("error[RUSTSEC-2024-0370]: proc-macro-error is unmaintained\n");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].id, "security/cargo-deny/RUSTSEC-2024-0370");
        assert_eq!(f[0].summary, "proc-macro-error is unmaintained");
    }
}
