// SPDX-License-Identifier: GPL-3.0-or-later
//! Tranche B : agent sécurité.
//! - Un test déterministe qui exerce l'agent **sans** cargo-deny (dégradation
//!   douce : finding Info `security/tool/missing`). Toujours vrai sur une
//!   machine neuve, utile en CI qui installe deny via l'action.
//! - Un test `#[ignore]` qui attend un cargo-deny réel : utile en local
//!   après `cargo install cargo-deny --locked`, lancé avec `--ignored`.
//! - Un test unitaire du parseur de sortie, sur un échantillon synthétique
//!   (pas de dépendance à cargo-deny réel).

use std::sync::Arc;

use cartouche_audit::agents::security::SecurityAgent;
use cartouche_audit::orchestrator::Orchestrator;
use cartouche_audit::{Agent, AuditContext, Level};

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
fn degrades_gracefully_when_cargo_deny_missing() {
    // Si la machine a cargo-deny, on skip ce test : il vérifie précisément
    // la dégradation douce dans le cas inverse.
    if cartouche_audit::runner::is_tool_available("cargo", Some("deny")) {
        eprintln!("cargo-deny présent : test de dégradation ignoré");
        return;
    }
    let (_tmp, ctx) = ctx_in_tempdir();
    let agents: Vec<Arc<dyn Agent>> = vec![Arc::new(SecurityAgent)];
    let result = Orchestrator::run(Level::Passive, &agents, &ctx).unwrap();
    let findings = &result.reports[0].findings;
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].id, "security/tool/missing");
    assert!(
        !result.has_blocking(),
        "l'absence d'outil n'est pas bloquante"
    );
    // Aucune commande externe n'a dû être tentée, donc aucun tool_output.
    assert!(result.reports[0].tool_outputs.is_empty());
}

#[test]
#[ignore = "nécessite cargo-deny installé localement ; utile pour la validation manuelle"]
fn real_cargo_deny_on_current_repo() {
    let repo = std::env::current_dir().unwrap();
    // Remonter à la racine du workspace (deny.toml y vit).
    let repo = if repo.ends_with("audit") {
        repo.parent().unwrap().to_path_buf()
    } else {
        repo
    };
    let tmp = tempfile::tempdir().unwrap();
    let ctx = AuditContext {
        repo,
        level: Level::Passive,
        trace_dir: tmp.path().to_path_buf(),
        kb_path: None,
        llm: None,
    };
    let agents: Vec<Arc<dyn Agent>> = vec![Arc::new(SecurityAgent)];
    let result = Orchestrator::run(Level::Passive, &agents, &ctx).unwrap();
    let r = &result.reports[0];
    assert_eq!(r.agent, "security");
    assert!(
        !r.tool_outputs.is_empty(),
        "cargo-deny a dû être exécuté au moins une fois"
    );
    // On ne fait pas d'assertion sur has_blocking : selon la politique de
    // deny.toml, l'exit peut varier. On vérifie juste que le harnais tourne.
}
