// SPDX-License-Identifier: GPL-3.0-or-later
//! Tranches F, G, H et I de bout en bout :
//! - N2 avec faux serveur Ollama local (`TcpListener`),
//! - N3 avec un vrai dépôt Git temporaire (worktree isolé, `CommandExit`,
//!   `AgentCrossCheck`, rejet sur diff cassé / commande hors liste blanche,
//!   nettoyage du worktree et dépôt source intact),
//! - détection de contradictions entre propositions qui se chevauchent,
//! - traces structurées (`run.json` horodaté, `report.md`, `.audit/latest`).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::thread;

use cartouche_audit::orchestrator::{Orchestrator, SCHEMA_VERSION};
use cartouche_audit::{
    Agent, AgentReport, AuditContext, Finding, Level, LlmConfig, Proposal, Severity, Verification,
    llm, report, trace,
};

fn git(repo: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("git doit être installé pour les tests N3");
    assert!(
        out.status.success(),
        "git {args:?} a échoué : {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Initialise un dépôt Git minimal contenant une petite lib Cargo.
fn init_cargo_git_repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"mini\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/lib.rs"),
        "pub fn answer() -> u32 {\n    41\n}\n",
    )
    .unwrap();

    git(root, &["init", "-b", "main"]);
    git(root, &["config", "user.email", "test@cartouche.local"]);
    git(root, &["config", "user.name", "Cartouche Test"]);
    // Évite les surprises CRLF/LF lors de `git apply` sous Windows.
    git(root, &["config", "core.autocrlf", "false"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "init"]);
    tmp
}

struct StaticProposer {
    name: &'static str,
    proposals: Vec<Proposal>,
}

impl Agent for StaticProposer {
    fn name(&self) -> &str {
        self.name
    }

    fn run_level_1(&self, _ctx: &AuditContext) -> AgentReport {
        AgentReport {
            agent: self.name.into(),
            findings: vec![Finding {
                id: format!("{}/check/sample", self.name),
                severity: Severity::Warning,
                category: "quality".into(),
                summary: "sample".into(),
                detail: "detail".into(),
                source_tool: "test".into(),
                location: None,
            }],
            tool_outputs: Vec::new(),
            reasoning: None,
            started_at: trace::now_iso8601(),
            duration_ms: 1,
        }
    }

    fn refine_level_2(&self, prev: AgentReport, ctx: &AuditContext) -> AgentReport {
        llm::refine_report(prev, ctx)
    }

    fn propose_level_3(&self, _prev: &AgentReport, _ctx: &AuditContext) -> Vec<Proposal> {
        self.proposals.clone()
    }
}

/// Agent de contre-vérification : bloque si `src/lib.rs` contient encore `41`.
struct AnswerChecker;

impl Agent for AnswerChecker {
    fn name(&self) -> &str {
        "answer-checker"
    }

    fn run_level_1(&self, ctx: &AuditContext) -> AgentReport {
        let content = std::fs::read_to_string(ctx.repo.join("src/lib.rs")).unwrap_or_default();
        let findings = if content.contains("42") {
            Vec::new()
        } else {
            vec![Finding {
                id: "answer-checker/wrong-value".into(),
                severity: Severity::Error,
                category: "quality".into(),
                summary: "La réponse doit valoir 42.".into(),
                detail: content,
                source_tool: "answer-checker".into(),
                location: None,
            }]
        };
        AgentReport {
            agent: self.name().into(),
            findings,
            tool_outputs: Vec::new(),
            reasoning: None,
            started_at: trace::now_iso8601(),
            duration_ms: 0,
        }
    }
}

const VALID_DIFF: &str = "\
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,3 +1,3 @@
 pub fn answer() -> u32 {
-    41
+    42
 }
";

const BROKEN_DIFF: &str = "\
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,3 +1,3 @@
 pub fn answer() -> u32 {
-    41
+    \"pas un u32\"
 }
";

#[test]
fn level_3_verifies_proposals_in_isolated_worktree_and_detects_overlaps() {
    let repo_dir = init_cargo_git_repo();
    let trace_dir = trace::default_run_dir(repo_dir.path()).unwrap();
    let ctx = AuditContext {
        repo: repo_dir.path().to_path_buf(),
        level: Level::Propose,
        trace_dir: trace_dir.clone(),
        kb_path: None,
        llm: None,
    };

    let p_ok_cmd = Proposal {
        finding_id: "a/valid-cmd".into(),
        rationale: "Passe à 42 (vérifié par cargo check).".into(),
        diff: VALID_DIFF.into(),
        verification: Verification::CommandExit {
            command: "cargo".into(),
            args: vec!["check".into()],
        },
        confidence: 0.9,
        verified: None,
        rejection_reason: None,
    };
    let p_bad_cmd = Proposal {
        finding_id: "a/broken-cmd".into(),
        rationale: "Introduit une erreur de type.".into(),
        diff: BROKEN_DIFF.into(),
        verification: Verification::CommandExit {
            command: "cargo".into(),
            args: vec!["check".into()],
        },
        confidence: 0.5,
        verified: None,
        rejection_reason: None,
    };
    let p_disallowed = Proposal {
        finding_id: "a/disallowed-cmd".into(),
        rationale: "Tente une commande hors liste blanche.".into(),
        diff: VALID_DIFF.into(),
        verification: Verification::CommandExit {
            command: "rm".into(),
            args: vec!["-rf".into(), ".".into()],
        },
        confidence: 0.1,
        verified: None,
        rejection_reason: None,
    };
    let p_cross_ok = Proposal {
        finding_id: "b/cross-ok".into(),
        rationale: "Passe à 42 (vérifié par answer-checker).".into(),
        diff: VALID_DIFF.into(),
        verification: Verification::AgentCrossCheck {
            agent: "answer-checker".into(),
        },
        confidence: 0.85,
        verified: None,
        rejection_reason: None,
    };
    let p_cross_fail = Proposal {
        finding_id: "b/cross-fail".into(),
        rationale: "Patch valide syntaxiquement mais ne met pas 42.".into(),
        diff: "--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -1,3 +1,3 @@\n pub fn answer() -> u32 {\n-    41\n+    43\n }\n".into(),
        verification: Verification::AgentCrossCheck {
            agent: "answer-checker".into(),
        },
        confidence: 0.4,
        verified: None,
        rejection_reason: None,
    };

    let agents: Vec<Arc<dyn Agent>> = vec![
        Arc::new(StaticProposer {
            name: "proposer-a",
            proposals: vec![p_ok_cmd, p_bad_cmd, p_disallowed],
        }),
        Arc::new(StaticProposer {
            name: "proposer-b",
            proposals: vec![p_cross_ok, p_cross_fail],
        }),
        Arc::new(AnswerChecker),
    ];

    let result = Orchestrator::run(Level::Propose, &agents, &ctx).unwrap();
    assert_eq!(result.schema_version, SCHEMA_VERSION);
    assert!(!result.started_at.is_empty());
    assert!(!result.finished_at.is_empty());
    assert_eq!(result.proposals.len(), 5);

    let by_id = |id: &str| {
        result
            .proposals
            .iter()
            .find(|p| p.finding_id == id)
            .unwrap()
    };
    assert_eq!(by_id("a/valid-cmd").verified, Some(true));
    assert!(by_id("a/valid-cmd").rejection_reason.is_none());

    assert_eq!(by_id("a/broken-cmd").verified, Some(false));
    assert!(by_id("a/broken-cmd").rejection_reason.is_some());

    assert_eq!(by_id("a/disallowed-cmd").verified, Some(false));
    assert!(
        by_id("a/disallowed-cmd")
            .rejection_reason
            .as_deref()
            .unwrap()
            .contains("liste blanche")
    );

    assert_eq!(by_id("b/cross-ok").verified, Some(true));
    assert_eq!(by_id("b/cross-fail").verified, Some(false));

    // Chevauchements détectés sur `src/lib.rs:1-3`.
    assert!(
        result
            .contradictions
            .iter()
            .any(|c| c.location_key == "src/lib.rs:1-3"),
        "contradictions attendues sur src/lib.rs:1-3 : {:#?}",
        result.contradictions
    );

    // Le dépôt de travail source n'a jamais été modifié.
    let untouched = std::fs::read_to_string(repo_dir.path().join("src/lib.rs")).unwrap();
    assert!(untouched.contains("41"));
    assert!(!untouched.contains("42"));

    // Aucun worktree temporaire résiduel.
    let wt_list = git(repo_dir.path(), &["worktree", "list", "--porcelain"]);
    assert_eq!(
        wt_list.matches("worktree ").count(),
        1,
        "worktree temporaire non nettoyé :\n{wt_list}"
    );

    // Tranche I : écriture rapport + lien `.audit/latest` (ou repli `latest.txt`).
    report::write(&trace_dir, &result).unwrap();
    trace::update_latest_link(repo_dir.path(), &trace_dir);
    let md = std::fs::read_to_string(trace_dir.join("report.md")).unwrap();
    assert!(md.contains("Motif de rejet"));
    assert!(md.contains("```diff"));
    let audit_root = repo_dir.path().join(".audit");
    assert!(
        audit_root.join("latest").exists() || audit_root.join("latest.txt").exists(),
        ".audit/latest ou .audit/latest.txt doit exister"
    );
}

#[test]
fn level_2_calls_local_ollama_and_preserves_deterministic_findings() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        let mut buf = [0u8; 8192];
        let _ = sock.read(&mut buf);
        let body =
            r#"{"message":{"role":"assistant","content":"Synthèse N2 : 1 avertissement mineur."}}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = sock.write_all(resp.as_bytes());
    });

    let tmp = tempfile::tempdir().unwrap();
    let trace_dir = tmp.path().join("trace");
    std::fs::create_dir_all(&trace_dir).unwrap();
    let ctx = AuditContext {
        repo: tmp.path().to_path_buf(),
        level: Level::DeepMulti,
        trace_dir,
        kb_path: None,
        llm: Some(LlmConfig {
            host: format!("http://{addr}"),
            model: "llama3.2".into(),
        }),
    };

    let agents: Vec<Arc<dyn Agent>> = vec![Arc::new(StaticProposer {
        name: "proposer-a",
        proposals: Vec::new(),
    })];
    let result = Orchestrator::run(Level::DeepMulti, &agents, &ctx).unwrap();
    handle.join().unwrap();

    assert_eq!(result.reports[0].findings.len(), 1);
    assert_eq!(
        result.reports[0].reasoning.as_deref(),
        Some("Synthèse N2 : 1 avertissement mineur.")
    );
}
