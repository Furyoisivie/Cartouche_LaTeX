// SPDX-License-Identifier: GPL-3.0-or-later
//! Orchestrateur : lance les agents en parallèle, détecte les
//! contradictions au N2, vérifie les propositions au N3, et agrège un
//! rapport final.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::{Agent, AgentReport, AuditContext, Finding, Level, Proposal, Result, Severity};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contradiction {
    /// Deux ou plusieurs findings pointant le même fichier+ligne avec des
    /// sévérités opposées (Info/Error, par exemple) ; ou deux propositions
    /// qui touchent la même zone sans compatibilité évidente.
    pub location_key: String,
    pub agent_findings: Vec<(String, String)>, // (agent, finding_id)
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditResult {
    pub level: Level,
    pub reports: Vec<AgentReport>,
    pub contradictions: Vec<Contradiction>,
    pub proposals: Vec<Proposal>,
    pub duration_ms: u64,
}

impl AuditResult {
    /// `true` si au moins un finding est `Error` ou `Critical`.
    pub fn has_blocking(&self) -> bool {
        self.reports.iter().any(|r| {
            r.findings
                .iter()
                .any(|f| matches!(f.severity, Severity::Error | Severity::Critical))
        })
    }
}

pub struct Orchestrator;

impl Orchestrator {
    pub fn run(level: Level, agents: &[Arc<dyn Agent>], ctx: &AuditContext) -> Result<AuditResult> {
        let t0 = Instant::now();

        // N1 en parallèle. `std::thread::scope` évite la dépendance tokio ou
        // rayon pour une poignée d'agents ; le coût d'orchestration reste
        // négligeable devant celui des outils externes qu'ils appellent.
        let mut reports: Vec<AgentReport> = std::thread::scope(|s| {
            let handles: Vec<_> = agents
                .iter()
                .map(|a| {
                    let a = Arc::clone(a);
                    let ctx = ctx.clone();
                    s.spawn(move || a.run_level_1(&ctx))
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("agent a paniqué"))
                .collect()
        });

        // N2 : chaque agent peut raffiner son rapport (optionnellement via LLM).
        if level.as_u8() >= 2 {
            reports = std::thread::scope(|s| {
                let handles: Vec<_> = reports
                    .into_iter()
                    .zip(agents.iter())
                    .map(|(prev, a)| {
                        let a = Arc::clone(a);
                        let ctx = ctx.clone();
                        s.spawn(move || a.refine_level_2(prev, &ctx))
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().expect("agent a paniqué"))
                    .collect()
            });
        }

        let contradictions = if level.as_u8() >= 2 {
            detect_contradictions(&reports)
        } else {
            Vec::new()
        };

        // N3 : propositions + vérifications. Au niveau A, aucun agent ne
        // propose rien ; cette boucle reste donc inactive. La logique de
        // vérification dans un worktree temporaire viendra en tranche H.
        let mut proposals: Vec<Proposal> = Vec::new();
        if level.as_u8() >= 3 {
            for (report, agent) in reports.iter().zip(agents.iter()) {
                proposals.extend(agent.propose_level_3(report, ctx));
            }
        }

        Ok(AuditResult {
            level,
            reports,
            contradictions,
            proposals,
            duration_ms: t0.elapsed().as_millis() as u64,
        })
    }
}

/// Détection de contradictions : plusieurs findings sur la même
/// `(file, line)` avec des sévérités « opposées » (Info vs Error+). Simple
/// heuristique de la tranche A ; les tranches suivantes la renforceront.
fn detect_contradictions(reports: &[AgentReport]) -> Vec<Contradiction> {
    let mut by_loc: HashMap<String, Vec<(&str, &Finding)>> = HashMap::new();
    for r in reports {
        for f in &r.findings {
            if let Some(loc) = &f.location {
                let key = format!("{}:{}", loc.rel, loc.line.unwrap_or(0));
                by_loc.entry(key).or_default().push((r.agent.as_str(), f));
            }
        }
    }
    let mut out = Vec::new();
    for (key, entries) in by_loc {
        if entries.len() < 2 {
            continue;
        }
        let min = entries.iter().map(|(_, f)| f.severity).min().unwrap();
        let max = entries.iter().map(|(_, f)| f.severity).max().unwrap();
        // « Opposition » = Info d'un côté, Error ou Critical de l'autre.
        if min == Severity::Info && (max == Severity::Error || max == Severity::Critical) {
            out.push(Contradiction {
                location_key: key,
                agent_findings: entries
                    .iter()
                    .map(|(a, f)| ((*a).to_string(), f.id.clone()))
                    .collect(),
                reason: "Sévérités opposées sur la même localisation.".into(),
            });
        }
    }
    out
}
