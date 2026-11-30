// SPDX-License-Identifier: GPL-3.0-or-later
//! Tranche E : agent performance sur le dépôt réel. Le workspace ne déclare
//! aucun benchmark : l'agent doit détecter l'absence via `cargo metadata
//! --no-deps`, émettre `performance/bench/none` (Info) et ne pas bloquer.

use std::path::PathBuf;
use std::sync::Arc;

use cartouche_audit::agents::performance::PerformanceAgent;
use cartouche_audit::orchestrator::Orchestrator;
use cartouche_audit::{Agent, AuditContext, Level, Severity};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn skips_cleanly_when_workspace_has_no_benches() {
    let tmp = tempfile::tempdir().unwrap();
    let trace = tmp.path().join("trace");
    std::fs::create_dir_all(&trace).unwrap();
    let ctx = AuditContext {
        repo: workspace_root(),
        level: Level::Passive,
        trace_dir: trace,
        kb_path: None,
        llm: None,
    };
    let agents: Vec<Arc<dyn Agent>> = vec![Arc::new(PerformanceAgent)];
    let result = Orchestrator::run(Level::Passive, &agents, &ctx).unwrap();
    assert!(!result.has_blocking());
    let r = &result.reports[0];
    assert_eq!(r.agent, "performance");
    assert_eq!(r.findings.len(), 1);
    assert_eq!(r.findings[0].id, "performance/bench/none");
    assert_eq!(r.findings[0].severity, Severity::Info);
    assert_eq!(r.tool_outputs.len(), 1);
}
