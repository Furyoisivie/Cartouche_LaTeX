// SPDX-License-Identifier: GPL-3.0-or-later
//! Sérialisation du résultat d'audit : `run.json` (structuré) et
//! `report.md` (lisible), écrits dans le `trace_dir`.

use std::fmt::Write as _;
use std::path::Path;

use crate::orchestrator::AuditResult;
use crate::{AuditError, Result};

pub fn write(trace_dir: &Path, result: &AuditResult) -> Result<()> {
    std::fs::create_dir_all(trace_dir).map_err(AuditError::Io)?;
    let json_path = trace_dir.join("run.json");
    std::fs::write(&json_path, serde_json::to_string_pretty(result)?)?;
    let md_path = trace_dir.join("report.md");
    std::fs::write(&md_path, render_markdown(result))?;
    Ok(())
}

pub fn render_markdown(result: &AuditResult) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "# Rapport d'audit Cartouche (niveau {})\n",
        result.level.as_u8()
    );
    let _ = writeln!(
        s,
        "- Dépôt : `{}`\n- Début : `{}` — Fin : `{}` ({} ms)\n- Agents : {} | Contradictions : {} | Propositions : {}\n",
        result.repo,
        result.started_at,
        result.finished_at,
        result.duration_ms,
        result.reports.len(),
        result.contradictions.len(),
        result.proposals.len(),
    );

    let blocking = result.has_blocking();
    let _ = writeln!(
        s,
        "**Statut** : {}\n",
        if blocking {
            "bloquant (au moins un finding Error/Critical)"
        } else {
            "aucun finding bloquant"
        }
    );

    let _ = writeln!(s, "## Résumé par agent\n");
    let _ = writeln!(s, "| Agent | Findings | Outils exécutés | Durée (ms) |");
    let _ = writeln!(s, "|---|---:|---:|---:|");
    for r in &result.reports {
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} |",
            r.agent,
            r.findings.len(),
            r.tool_outputs.len(),
            r.duration_ms
        );
    }
    let _ = writeln!(s);

    for r in &result.reports {
        let _ = writeln!(s, "## Agent : {}\n", r.agent);
        if r.findings.is_empty() {
            let _ = writeln!(s, "Aucun finding.\n");
        } else {
            for f in &r.findings {
                let _ = writeln!(
                    s,
                    "- **[{}] {}** ({}, {})\n  - {}\n  - Source : `{}`",
                    severity_label(&f.severity),
                    f.summary,
                    f.category,
                    f.id,
                    f.detail.trim(),
                    f.source_tool
                );
                if let Some(loc) = &f.location {
                    let _ = writeln!(
                        s,
                        "  - Localisation : `{}`:{}",
                        loc.rel,
                        loc.line.unwrap_or(0)
                    );
                }
            }
            let _ = writeln!(s);
        }
        if let Some(reasoning) = &r.reasoning {
            let _ = writeln!(s, "**Raisonnement (N2)** :\n\n{}\n", reasoning.trim());
        }
    }

    if !result.contradictions.is_empty() {
        let _ = writeln!(s, "## Contradictions détectées\n");
        for c in &result.contradictions {
            let _ = writeln!(s, "- `{}` : {}", c.location_key, c.reason);
            for (agent, finding) in &c.agent_findings {
                let _ = writeln!(s, "  - {} → `{}`", agent, finding);
            }
        }
        let _ = writeln!(s);
    }

    if !result.proposals.is_empty() {
        let _ = writeln!(s, "## Propositions (niveau 3)\n");
        for p in &result.proposals {
            let verified = match p.verified {
                Some(true) => "vérifiée",
                Some(false) => "**rejetée** (vérification échouée)",
                None => "non vérifiée",
            };
            let _ = writeln!(
                s,
                "- `{}` (confiance {:.2}, {}) : {}",
                p.finding_id, p.confidence, verified, p.rationale
            );
            if let Some(reason) = &p.rejection_reason {
                let _ = writeln!(s, "  - Motif de rejet : {reason}");
            }
            if !p.diff.trim().is_empty() {
                let _ = writeln!(s, "\n```diff\n{}\n```", p.diff.trim_end());
            }
            let _ = writeln!(s);
        }
    }

    s
}

fn severity_label(s: &crate::Severity) -> &'static str {
    use crate::Severity::*;
    match s {
        Info => "Info",
        Warning => "Avertissement",
        Error => "Erreur",
        Critical => "Critique",
    }
}
