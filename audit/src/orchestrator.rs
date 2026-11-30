// SPDX-License-Identifier: GPL-3.0-or-later
//! Orchestrateur : lance les agents en parallèle, détecte les
//! contradictions au N2+, vérifie les propositions dans un worktree
//! temporaire au N3, et agrège un rapport final horodaté.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::{Agent, AgentReport, AuditContext, Finding, Level, Proposal, Result, Severity, trace};

/// Version du schéma JSON produit dans `run.json`.
pub const SCHEMA_VERSION: u32 = 1;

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
    pub schema_version: u32,
    pub level: Level,
    pub repo: String,
    pub started_at: String,
    pub finished_at: String,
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
        let started_at = trace::now_iso8601();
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

        let mut contradictions = if level.as_u8() >= 2 {
            detect_finding_contradictions(&reports)
        } else {
            Vec::new()
        };

        // N3 : collecte des propositions, détection de chevauchements entre
        // diffs, puis vérification systématique dans un worktree Git temporaire.
        let mut proposals: Vec<Proposal> = Vec::new();
        if level.as_u8() >= 3 {
            let mut tagged: Vec<(String, Proposal)> = Vec::new();
            for (report, agent) in reports.iter().zip(agents.iter()) {
                for p in agent.propose_level_3(report, ctx) {
                    tagged.push((agent.name().to_string(), p));
                }
            }
            contradictions.extend(detect_proposal_contradictions(&tagged));

            for (_, mut proposal) in tagged {
                crate::verify::verify_proposal(&mut proposal, agents, ctx);
                proposals.push(proposal);
            }
        }

        let finished_at = trace::now_iso8601();
        Ok(AuditResult {
            schema_version: SCHEMA_VERSION,
            level,
            repo: ctx.repo.to_string_lossy().into_owned(),
            started_at,
            finished_at,
            reports,
            contradictions,
            proposals,
            duration_ms: t0.elapsed().as_millis() as u64,
        })
    }
}

/// Détection de contradictions entre findings (N2+) :
/// plusieurs findings pointant la même localisation `(fichier, ligne)` avec
/// des sévérités opposées (`Info` d'un côté, `Error`/`Critical` de l'autre).
/// Utilise un `BTreeMap` pour un ordre déterministe dans le rapport.
pub(crate) fn detect_finding_contradictions(reports: &[AgentReport]) -> Vec<Contradiction> {
    let mut by_loc: BTreeMap<String, Vec<(&str, &Finding)>> = BTreeMap::new();
    for r in reports {
        for f in &r.findings {
            if let Some(loc) = &f.location {
                let rel = normalize_rel(&loc.rel);
                let key = format!("{rel}:{}", loc.line.unwrap_or(0));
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
        if min == Severity::Info && matches!(max, Severity::Error | Severity::Critical) {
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

/// Hunk d'un diff unifié ramené aux lignes de l'ancien fichier (1-indexé,
/// bornes incluses).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiffHunk {
    pub file: String,
    pub start: u32,
    pub end: u32,
}

/// Extrait les plages de lignes touchées dans un patch unifié (`--- a/...`,
/// `+++ b/...`, `@@ -start[,count] +... @@`).
pub(crate) fn parse_unified_diff_hunks(diff: &str) -> Vec<DiffHunk> {
    let mut out = Vec::new();
    let mut current_file: Option<String> = None;

    for raw in diff.lines() {
        let line = raw.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix("--- ") {
            let path = clean_diff_path(rest);
            if path != "/dev/null" {
                current_file = Some(path);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("+++ ") {
            let path = clean_diff_path(rest);
            if path != "/dev/null" {
                current_file = Some(path);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("@@ -")
            && let Some(file) = &current_file
            && let Some((old_range, _)) = rest.split_once(' ')
        {
            let (start, count) = match old_range.split_once(',') {
                Some((s, c)) => (s.parse::<u32>().ok(), c.parse::<u32>().ok()),
                None => (old_range.parse::<u32>().ok(), Some(1)),
            };
            if let (Some(start), Some(count)) = (start, count) {
                let end = if count == 0 {
                    start
                } else {
                    start.saturating_add(count - 1)
                };
                out.push(DiffHunk {
                    file: file.clone(),
                    start,
                    end,
                });
            }
        }
    }
    out
}

/// Détection de contradictions entre propositions (N3) : deux propositions
/// dont les hunks modifient des lignes qui se chevauchent dans le même fichier.
pub(crate) fn detect_proposal_contradictions(
    proposals: &[(String, Proposal)],
) -> Vec<Contradiction> {
    let parsed: Vec<Vec<DiffHunk>> = proposals
        .iter()
        .map(|(_, p)| parse_unified_diff_hunks(&p.diff))
        .collect();

    let mut out = Vec::new();
    let mut seen: BTreeSet<(usize, usize, String)> = BTreeSet::new();

    for i in 0..proposals.len() {
        for j in (i + 1)..proposals.len() {
            for ha in &parsed[i] {
                for hb in &parsed[j] {
                    if ha.file != hb.file {
                        continue;
                    }
                    if ha.start <= hb.end && hb.start <= ha.end {
                        let lo = ha.start.max(hb.start);
                        let hi = ha.end.min(hb.end);
                        let key = if lo == hi {
                            format!("{}:{lo}", ha.file)
                        } else {
                            format!("{}:{lo}-{hi}", ha.file)
                        };
                        if seen.insert((i, j, key.clone())) {
                            out.push(Contradiction {
                                location_key: key,
                                agent_findings: vec![
                                    (proposals[i].0.clone(), proposals[i].1.finding_id.clone()),
                                    (proposals[j].0.clone(), proposals[j].1.finding_id.clone()),
                                ],
                                reason: "Deux propositions modifient des lignes qui se chevauchent dans le même fichier.".into(),
                            });
                        }
                    }
                }
            }
        }
    }
    out
}

fn clean_diff_path(raw: &str) -> String {
    // Retire un éventuel horodatage après tabulation (`+++ b/foo.rs\t2026-...`).
    let path = raw.split('\t').next().unwrap_or(raw).trim();
    let stripped = path
        .strip_prefix("a/")
        .or_else(|| path.strip_prefix("b/"))
        .unwrap_or(path);
    normalize_rel(stripped)
}

fn normalize_rel(s: &str) -> String {
    s.replace('\\', "/").trim_start_matches("./").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FileLoc, Verification};
    use pretty_assertions::assert_eq;

    fn sample_proposal(id: &str, diff: &str) -> Proposal {
        Proposal {
            finding_id: id.into(),
            rationale: "fix".into(),
            diff: diff.into(),
            verification: Verification::CommandExit {
                command: "cargo".into(),
                args: vec!["check".into()],
            },
            confidence: 0.8,
            verified: None,
            rejection_reason: None,
        }
    }

    #[test]
    fn parses_unified_diff_hunks() {
        let diff = "\
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -10,4 +10,5 @@ fn foo() {
-    old();
+    new();
@@ -40 +41,2 @@
-x
+y
";
        assert_eq!(
            parse_unified_diff_hunks(diff),
            vec![
                DiffHunk {
                    file: "src/lib.rs".into(),
                    start: 10,
                    end: 13
                },
                DiffHunk {
                    file: "src/lib.rs".into(),
                    start: 40,
                    end: 40
                },
            ]
        );
    }

    #[test]
    fn detects_overlapping_proposals_and_ignores_disjoint() {
        let p1 = sample_proposal(
            "quality/1",
            "--- a/src/main.rs\n+++ b/src/main.rs\n@@ -10,5 +10,5 @@\n",
        );
        let p2 = sample_proposal(
            "security/1",
            "--- a/src/main.rs\n+++ b/src/main.rs\n@@ -13,4 +13,4 @@\n",
        );
        let p3 = sample_proposal(
            "deps/1",
            "--- a/src/main.rs\n+++ b/src/main.rs\n@@ -30,2 +30,2 @@\n",
        );
        let c = detect_proposal_contradictions(&[
            ("quality".into(), p1),
            ("security".into(), p2),
            ("dependencies".into(), p3),
        ]);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].location_key, "src/main.rs:13-14");
        assert_eq!(
            c[0].agent_findings,
            vec![
                ("quality".into(), "quality/1".into()),
                ("security".into(), "security/1".into()),
            ]
        );
    }

    #[test]
    fn detects_opposing_finding_severities_normalizing_slashes() {
        let r1 = AgentReport {
            agent: "quality".into(),
            findings: vec![Finding {
                id: "q/1".into(),
                severity: Severity::Error,
                category: "quality".into(),
                summary: "err".into(),
                detail: "d".into(),
                source_tool: "clippy".into(),
                location: Some(FileLoc {
                    rel: r"src\lib.rs".into(),
                    line: Some(42),
                }),
            }],
            tool_outputs: Vec::new(),
            reasoning: None,
            started_at: String::new(),
            duration_ms: 0,
        };
        let r2 = AgentReport {
            agent: "echo".into(),
            findings: vec![Finding {
                id: "e/1".into(),
                severity: Severity::Info,
                category: "quality".into(),
                summary: "ok".into(),
                detail: "d".into(),
                source_tool: "echo".into(),
                location: Some(FileLoc {
                    rel: "src/lib.rs".into(),
                    line: Some(42),
                }),
            }],
            tool_outputs: Vec::new(),
            reasoning: None,
            started_at: String::new(),
            duration_ms: 0,
        };
        let c = detect_finding_contradictions(&[r1, r2]);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].location_key, "src/lib.rs:42");
    }
}
