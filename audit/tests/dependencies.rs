// SPDX-License-Identifier: GPL-3.0-or-later
//! Tranche D : agent dépendances de bout en bout. `cargo metadata` réel
//! sur ce dépôt, croisé avec une vraie base `kb` construite depuis des
//! fiches `.md` par le scanner du Palier 2 (`ingest_dependencies_folder`).
//!
//! Les assertions portent sur `rusqlite`, dépendance directe de `crates/kb`,
//! pour rester stables quand le reste du graphe évolue.

use std::path::PathBuf;
use std::sync::Arc;

use cartouche_audit::agents::dependencies::DependenciesAgent;
use cartouche_audit::orchestrator::Orchestrator;
use cartouche_audit::{Agent, AuditContext, Level, Severity};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn run(kb_path: Option<PathBuf>) -> (tempfile::TempDir, Vec<cartouche_audit::Finding>) {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = AuditContext {
        repo: workspace_root(),
        level: Level::Passive,
        trace_dir: tmp.path().join("trace"),
        kb_path,
        llm: None,
    };
    std::fs::create_dir_all(&ctx.trace_dir).unwrap();
    let agents: Vec<Arc<dyn Agent>> = vec![Arc::new(DependenciesAgent)];
    let result = Orchestrator::run(Level::Passive, &agents, &ctx).unwrap();
    let r = result.reports.into_iter().next().unwrap();
    assert_eq!(r.tool_outputs.len(), 1, "cargo metadata lancé une fois");
    assert_eq!(r.tool_outputs[0].exit_code, Some(0));
    (tmp, r.findings)
}

#[test]
fn without_kb_reports_info_and_no_error() {
    let (_tmp, f) = run(None);
    assert!(f.iter().any(|x| x.id == "dependencies/kb/none"));
    assert!(
        f.iter().all(|x| x.severity < Severity::Error),
        "aucun finding bloquant attendu sans base : {f:#?}"
    );
}

#[test]
fn missing_kb_file_is_not_created() {
    let tmp = tempfile::tempdir().unwrap();
    let absent = tmp.path().join("absente.sqlite");
    let (_t, f) = run(Some(absent.clone()));
    assert!(f.iter().any(|x| x.id == "dependencies/kb/unreadable"));
    assert!(!absent.exists(), "la base absente ne doit pas être créée");
}

#[test]
fn real_kb_sheets_are_cross_checked() {
    let tmp = tempfile::tempdir().unwrap();
    let sheets = tmp.path().join("dependencies");
    std::fs::create_dir_all(&sheets).unwrap();
    // Fiche obsolète : version épinglée d'avant RUSTSEC-2026-0459, licence fausse.
    std::fs::write(
        sheets.join("rusqlite.md"),
        "---\nname: rusqlite\nkind: crate\nversion_pinned: 0.37.0\nlicense: Apache-2.0\n\
decision: retenu\n---\nSQLite embarqué pour la base de connaissances.\n",
    )
    .unwrap();
    // Fiche d'une crate que le dépôt n'utilise pas directement.
    std::fs::write(
        sheets.join("left-pad.md"),
        "---\nname: left-pad\nkind: crate\n---\n",
    )
    .unwrap();

    let db = tmp.path().join("kb.sqlite");
    {
        let kb = kb::Kb::open(&db).unwrap();
        let sum = kb::ingest::ingest_dependencies_folder(&kb, &sheets).unwrap();
        assert_eq!(sum.added, 2);
    }

    let (_t, f) = run(Some(db));
    let ids: Vec<&str> = f.iter().map(|x| x.id.as_str()).collect();
    for expected in [
        "dependencies/sheet/version/rusqlite",
        "dependencies/sheet/license/rusqlite",
        "dependencies/sheet/incomplete/rusqlite",
        "dependencies/sheet/orphan/left-pad",
        "dependencies/sheet/missing",
    ] {
        assert!(ids.contains(&expected), "{expected} absent de {ids:#?}");
    }
    let missing = f
        .iter()
        .find(|x| x.id == "dependencies/sheet/missing")
        .unwrap();
    assert!(!missing.detail.contains("- rusqlite\n"));
    assert!(missing.detail.contains("- serde"));
}
