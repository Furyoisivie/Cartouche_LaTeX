// SPDX-License-Identifier: GPL-3.0-or-later
//! Tranche A : l'orchestrateur lance l'agent echo, produit un rapport
//! markdown + JSON avec au moins un finding Info, sans finding bloquant.

use std::sync::Arc;

use cartouche_audit::agents::echo::EchoAgent;
use cartouche_audit::orchestrator::Orchestrator;
use cartouche_audit::{Agent, AuditContext, Level, report};

fn ctx_in_tempdir() -> (tempfile::TempDir, AuditContext) {
    let tmp = tempfile::tempdir().unwrap();
    let trace = tmp.path().join("trace");
    std::fs::create_dir_all(&trace).unwrap();
    let ctx = AuditContext {
        repo: tmp.path().to_path_buf(),
        level: Level::Passive,
        trace_dir: trace,
        kb_path: None,
        llm: None,
    };
    (tmp, ctx)
}

#[test]
fn level_1_runs_echo_without_blocking() {
    let (_tmp, ctx) = ctx_in_tempdir();
    let agents: Vec<Arc<dyn Agent>> = vec![Arc::new(EchoAgent)];
    let result = Orchestrator::run(Level::Passive, &agents, &ctx).unwrap();
    assert_eq!(result.reports.len(), 1);
    assert_eq!(result.reports[0].agent, "echo");
    assert_eq!(result.reports[0].findings.len(), 1);
    assert_eq!(result.reports[0].findings[0].id, "echo/demo/started");
    assert!(
        !result.has_blocking(),
        "l'agent echo ne doit jamais bloquer"
    );
    assert!(result.contradictions.is_empty());
    assert!(result.proposals.is_empty());
    assert!(result.reports[0].reasoning.is_none(), "pas de LLM au N1");
}

#[test]
fn level_2_adds_reasoning_marker() {
    let (_tmp, mut ctx) = ctx_in_tempdir();
    ctx.level = Level::DeepMulti;
    let agents: Vec<Arc<dyn Agent>> = vec![Arc::new(EchoAgent)];
    let result = Orchestrator::run(Level::DeepMulti, &agents, &ctx).unwrap();
    assert!(
        result.reports[0].reasoning.is_some(),
        "le N2 appelle refine"
    );
}

#[test]
fn report_markdown_includes_agent_and_status() {
    let (_tmp, ctx) = ctx_in_tempdir();
    let agents: Vec<Arc<dyn Agent>> = vec![Arc::new(EchoAgent)];
    let result = Orchestrator::run(Level::Passive, &agents, &ctx).unwrap();
    let md = report::render_markdown(&result);
    assert!(md.contains("# Rapport d'audit Cartouche (niveau 1)"));
    assert!(md.contains("## Agent : echo"));
    assert!(md.contains("aucun finding bloquant"));
}

#[test]
fn report_writes_files() {
    let (_tmp, ctx) = ctx_in_tempdir();
    let agents: Vec<Arc<dyn Agent>> = vec![Arc::new(EchoAgent)];
    let result = Orchestrator::run(Level::Passive, &agents, &ctx).unwrap();
    report::write(&ctx.trace_dir, &result).unwrap();
    assert!(ctx.trace_dir.join("run.json").exists());
    assert!(ctx.trace_dir.join("report.md").exists());
    let parsed: serde_json::Value =
        serde_json::from_slice(&std::fs::read(ctx.trace_dir.join("run.json")).unwrap()).unwrap();
    assert_eq!(parsed["reports"][0]["agent"], "echo");
}
