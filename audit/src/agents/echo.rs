// SPDX-License-Identifier: GPL-3.0-or-later
//! Agent de démonstration. Vérifie que le harnais tourne de bout en bout
//! sans consommer d'outil externe : émet un `Finding` Info trivial.

use std::time::Instant;

use crate::{Agent, AgentReport, AuditContext, Finding, Severity};

pub struct EchoAgent;

impl Agent for EchoAgent {
    fn name(&self) -> &str {
        "echo"
    }

    fn run_level_1(&self, ctx: &AuditContext) -> AgentReport {
        let t0 = Instant::now();
        AgentReport {
            agent: self.name().to_string(),
            findings: vec![Finding {
                id: "echo/demo/started".into(),
                severity: Severity::Info,
                category: "quality".into(),
                summary: "Agent echo : harnais d'audit démarré.".into(),
                detail: format!(
                    "Audit niveau {} lancé sur `{}`. Dossier de trace : `{}`.",
                    ctx.level.as_u8(),
                    ctx.repo.display(),
                    ctx.trace_dir.display(),
                ),
                source_tool: "none".into(),
                location: None,
            }],
            tool_outputs: Vec::new(),
            reasoning: None,
            started_at: crate::trace::now_iso8601(),
            duration_ms: t0.elapsed().as_millis() as u64,
        }
    }

    fn refine_level_2(&self, mut prev: AgentReport, _ctx: &AuditContext) -> AgentReport {
        // Pas de LLM : on documente juste la transition de niveau pour
        // montrer que le harnais appelle bien refine au N2.
        prev.reasoning =
            Some("Agent echo : aucun raisonnement LLM à ce niveau (démonstration).".into());
        prev
    }
}
