// SPDX-License-Identifier: GPL-3.0-or-later
//! Agent qualité (Palier 3, tranche C). N1 : `cargo fmt --check`,
//! `cargo clippy` puis `cargo test`, soit les trois premières étapes
//! bloquantes de la CI. Pas d'appel LLM ici.
//!
//! - **rustfmt** : `cargo fmt --all --check`. Un finding `Error` par
//!   fichier mal formaté (la CI s'arrête sur cette étape).
//! - **clippy** est lancé en `--message-format=json` (aucune regex sur la
//!   sortie humaine) avec `--keep-going`, **sans** `-D warnings` pour que
//!   la compilation ne s'arrête pas au premier crate fautif. Chaque
//!   diagnostic devient un `Finding` localisé. Comme le dépôt impose
//!   `-D warnings` en CI, un finding de synthèse `Error` est ajouté dès
//!   qu'il reste au moins un avertissement.
//! - **cargo test** est lancé en `--no-fail-fast`. Les échecs sont
//!   consolidés par cible de test (`-p kb --lib`, `-p cartouche --test
//!   fs_conflict`...) : un finding par cible, qui liste les tests fautifs.
//!   Le crate `cartouche-audit` est exclu : ses tests d'intégration
//!   forcent la réédition du binaire `cartouche-audit.exe`, verrouillé par
//!   Windows tant que l'audit tourne.

use std::collections::HashSet;
use std::time::Instant;

use serde_json::Value;

use crate::runner::{self, RunOptions, RunResult};
use crate::{Agent, AgentReport, AuditContext, FileLoc, Finding, Severity};

pub struct QualityAgent;

impl QualityAgent {
    const NAME: &'static str = "quality";
}

impl Agent for QualityAgent {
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

        // 0. rustfmt
        if runner::is_tool_available("cargo", Some("fmt")) {
            let opts = RunOptions {
                agent: Self::NAME,
                cwd: &ctx.repo,
                trace_dir: &ctx.trace_dir,
                slug: "cargo-fmt-check",
            };
            match runner::run("cargo", &["fmt", "--all", "--check"], &opts) {
                Ok(r) => {
                    report.tool_outputs.push(r.tool_output.clone());
                    report
                        .findings
                        .extend(fmt_findings(&r, &ctx.repo.to_string_lossy()));
                }
                Err(e) => report.findings.push(runner_error("fmt", &e)),
            }
        }

        // 1. clippy
        if runner::is_tool_available("cargo", Some("clippy")) {
            let opts = RunOptions {
                agent: Self::NAME,
                cwd: &ctx.repo,
                trace_dir: &ctx.trace_dir,
                slug: "cargo-clippy",
            };
            let args = [
                "clippy",
                "--workspace",
                "--all-targets",
                "--keep-going",
                "--message-format=json",
            ];
            match runner::run("cargo", &args, &opts) {
                Ok(r) => {
                    report.tool_outputs.push(r.tool_output.clone());
                    report.findings.extend(clippy_findings(&r));
                }
                Err(e) => report.findings.push(runner_error("clippy", &e)),
            }
        } else {
            report.findings.push(Finding {
                id: "quality/tool/clippy-missing".into(),
                severity: Severity::Info,
                category: "quality".into(),
                summary: "cargo clippy n'est pas installé localement.".into(),
                detail: "Installer avec `rustup component add clippy`.".into(),
                source_tool: "runner".into(),
                location: None,
            });
        }

        // 2. cargo test
        let opts = RunOptions {
            agent: Self::NAME,
            cwd: &ctx.repo,
            trace_dir: &ctx.trace_dir,
            slug: "cargo-test",
        };
        let args = [
            "test",
            "--workspace",
            "--exclude",
            "cartouche-audit",
            "--no-fail-fast",
        ];
        match runner::run("cargo", &args, &opts) {
            Ok(r) => {
                report.tool_outputs.push(r.tool_output.clone());
                report.findings.extend(test_findings(&r));
            }
            Err(e) => report.findings.push(runner_error("test", &e)),
        }

        report.duration_ms = t0.elapsed().as_millis() as u64;
        report
    }

    fn refine_level_2(&self, prev: AgentReport, ctx: &AuditContext) -> AgentReport {
        crate::llm::refine_report(prev, ctx)
    }
}

fn runner_error(tool: &str, e: &crate::AuditError) -> Finding {
    Finding {
        id: format!("quality/runner/{tool}"),
        severity: Severity::Error,
        category: "quality".into(),
        summary: format!("Lancement de cargo {tool} impossible."),
        detail: format!("{e}"),
        source_tool: "runner".into(),
        location: None,
    }
}

// ---------------------------------------------------------------------------
// rustfmt
// ---------------------------------------------------------------------------

fn fmt_findings(result: &RunResult, repo: &str) -> Vec<Finding> {
    let files = parse_fmt_check(&result.stdout, repo);
    let mut out: Vec<Finding> = files
        .into_iter()
        .map(|(rel, lines)| Finding {
            id: format!("quality/rustfmt/{rel}"),
            severity: Severity::Error,
            category: "quality".into(),
            summary: format!("`{rel}` n'est pas formaté (rustfmt) : bloquant en CI."),
            detail: format!(
                "Écarts aux lignes {}. Corriger avec `cargo fmt --all`.",
                lines
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            source_tool: "rustfmt".into(),
            location: Some(FileLoc {
                rel,
                line: lines.first().copied(),
            }),
        })
        .collect();
    if out.is_empty() && result.status.is_some_and(|c| c != 0) {
        out.push(Finding {
            id: "quality/rustfmt/nonzero".into(),
            severity: Severity::Error,
            category: "quality".into(),
            summary: format!(
                "cargo fmt --check a quitté avec le code {}.",
                result.status.unwrap_or_default()
            ),
            detail: tail(&result.stderr, 40),
            source_tool: "rustfmt".into(),
            location: None,
        });
    }
    out
}

/// Extrait les lignes `Diff in <chemin>:<ligne>:` de `cargo fmt --check`,
/// regroupées par fichier (ordre d'apparition). Le chemin est rendu relatif
/// au dépôt, sans préfixe `\\?\`, avec des `/`.
pub(crate) fn parse_fmt_check(stdout: &str, repo: &str) -> Vec<(String, Vec<u32>)> {
    let norm = |p: &str| p.trim_start_matches(r"\\?\").replace('\\', "/");
    let repo = norm(repo);
    let repo = repo.trim_end_matches('/');
    let mut out: Vec<(String, Vec<u32>)> = Vec::new();
    for line in stdout.lines() {
        let Some(rest) = line.trim().strip_prefix("Diff in ") else {
            continue;
        };
        // Forme : `<chemin>:<ligne>:` (le chemin peut contenir `D:`).
        let rest = rest.trim_end_matches(':');
        let Some((path, line_no)) = rest.rsplit_once(':') else {
            continue;
        };
        let path = norm(path);
        let rel = path
            .strip_prefix(repo)
            .map(|p| p.trim_start_matches('/').to_string())
            .unwrap_or(path);
        let line_no = line_no.parse().unwrap_or(0);
        match out.iter_mut().find(|(f, _)| *f == rel) {
            Some((_, lines)) => lines.push(line_no),
            None => out.push((rel, vec![line_no])),
        }
    }
    for (_, lines) in &mut out {
        lines.sort_unstable();
    }
    out
}

// ---------------------------------------------------------------------------
// clippy
// ---------------------------------------------------------------------------

fn clippy_findings(result: &RunResult) -> Vec<Finding> {
    let mut out = parse_clippy_json(&result.stdout);
    let warnings = out
        .iter()
        .filter(|f| f.severity == Severity::Warning)
        .count();
    let errors = out.iter().filter(|f| f.severity == Severity::Error).count();

    if warnings > 0 {
        out.push(Finding {
            id: "quality/clippy/deny-warnings".into(),
            severity: Severity::Error,
            category: "quality".into(),
            summary: format!(
                "{warnings} avertissement(s) clippy : bloquant en CI (`-D warnings`)."
            ),
            detail: "La CI lance `cargo clippy --workspace --all-targets -- -D warnings`. \
Tout avertissement y devient une erreur."
                .into(),
            source_tool: "clippy".into(),
            location: None,
        });
    }

    // clippy a échoué sans diagnostic exploitable (ex. erreur de résolution
    // de dépendances) : on garde le signal.
    if warnings == 0 && errors == 0 && result.status.is_some_and(|c| c != 0) {
        out.push(Finding {
            id: "quality/clippy/nonzero".into(),
            severity: Severity::Error,
            category: "quality".into(),
            summary: format!(
                "cargo clippy a quitté avec le code {}.",
                result.status.unwrap_or_default()
            ),
            detail: tail(&result.stderr, 40),
            source_tool: "clippy".into(),
            location: None,
        });
    }
    out
}

/// Parse le flux `--message-format=json` de cargo. Ne garde que les
/// `compiler-message` de niveau `warning` ou `error` qui portent un span
/// primaire (les lignes de synthèse « N warnings emitted » n'en ont pas).
/// Déduplique : avec `--all-targets`, un même diagnostic sort souvent pour
/// la cible `lib` et la cible `test` du même crate.
pub(crate) fn parse_clippy_json(stdout: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut seen: HashSet<(String, String, u32, String)> = HashSet::new();

    for line in stdout.lines() {
        let line = line.trim();
        if !line.starts_with('{') {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v.get("reason").and_then(Value::as_str) != Some("compiler-message") {
            continue;
        }
        let Some(msg) = v.get("message") else {
            continue;
        };
        let severity = match msg.get("level").and_then(Value::as_str) {
            Some("warning") => Severity::Warning,
            Some("error") => Severity::Error,
            _ => continue,
        };
        let Some(span) = msg
            .get("spans")
            .and_then(Value::as_array)
            .and_then(|spans| {
                spans
                    .iter()
                    .find(|s| s.get("is_primary").and_then(Value::as_bool) == Some(true))
            })
        else {
            continue;
        };
        let file = span
            .get("file_name")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .replace('\\', "/");
        let line_no = span.get("line_start").and_then(Value::as_u64).unwrap_or(0) as u32;
        let code = msg
            .get("code")
            .and_then(|c| c.get("code"))
            .and_then(Value::as_str)
            .unwrap_or("rustc")
            .to_string();
        let text = msg
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        if !seen.insert((code.clone(), file.clone(), line_no, text.clone())) {
            continue;
        }

        let rendered = msg
            .get("rendered")
            .and_then(Value::as_str)
            .unwrap_or(&text)
            .to_string();
        out.push(Finding {
            id: format!("quality/clippy/{code}/{file}:{line_no}"),
            severity,
            category: "quality".into(),
            summary: format!("[{code}] {text}"),
            detail: rendered,
            source_tool: "clippy".into(),
            location: Some(FileLoc {
                rel: file,
                line: Some(line_no),
            }),
        });
    }
    out
}

// ---------------------------------------------------------------------------
// cargo test
// ---------------------------------------------------------------------------

/// Bloc de résultats d'un binaire de test (entre deux `test result:`).
#[derive(Debug, Default, PartialEq)]
pub(crate) struct FailedBlock {
    pub tests: Vec<String>,
}

fn test_findings(result: &RunResult) -> Vec<Finding> {
    let blocks = parse_test_stdout(&result.stdout);
    let targets = parse_failed_targets(&result.stderr);
    let mut out = Vec::new();

    // Les blocs fautifs sur stdout et la liste « N targets failed » sur
    // stderr sont dans le même ordre d'exécution. Si les comptes divergent
    // (sortie inattendue), on ne devine pas : cible marquée inconnue.
    let aligned = blocks.len() == targets.len();
    for (i, block) in blocks.iter().enumerate() {
        let target = if aligned {
            targets[i].clone()
        } else {
            format!("cible inconnue #{}", i + 1)
        };
        out.push(Finding {
            id: format!("quality/test/{}", slugify(&target)),
            severity: Severity::Error,
            category: "quality".into(),
            summary: format!("{} test(s) en échec dans `{target}`.", block.tests.len()),
            detail: block
                .tests
                .iter()
                .map(|t| format!("- {t}"))
                .collect::<Vec<_>>()
                .join("\n"),
            source_tool: "cargo test".into(),
            location: None,
        });
    }

    // Échec sans test fautif identifié : compilation des tests cassée,
    // ou cible fautive sans bloc (panic du harnais de test).
    if out.is_empty() && result.status.is_some_and(|c| c != 0) {
        out.push(Finding {
            id: "quality/test/nonzero".into(),
            severity: Severity::Error,
            category: "quality".into(),
            summary: format!(
                "cargo test a quitté avec le code {} sans test fautif identifié.",
                result.status.unwrap_or_default()
            ),
            detail: tail(&result.stderr, 40),
            source_tool: "cargo test".into(),
            location: None,
        });
    }
    out
}

/// Parcourt la sortie standard de `cargo test` et retourne un bloc par
/// binaire de test en échec, avec les noms des tests `... FAILED`.
pub(crate) fn parse_test_stdout(stdout: &str) -> Vec<FailedBlock> {
    let mut out = Vec::new();
    let mut current = FailedBlock::default();
    for line in stdout.lines() {
        let line = line.trim_end();
        if let Some(rest) = line.strip_prefix("test ")
            && let Some(name) = rest.strip_suffix(" ... FAILED")
        {
            current.tests.push(name.trim().to_string());
            continue;
        }
        if line.starts_with("test result:") {
            let block = std::mem::take(&mut current);
            if line.starts_with("test result: FAILED") {
                out.push(block);
            }
        }
    }
    out
}

/// Extrait la liste finale émise par `--no-fail-fast` sur stderr :
///
/// ```text
/// error: 2 targets failed:
///     `-p kb --lib`
///     `-p cartouche --test fs_conflict`
/// ```
pub(crate) fn parse_failed_targets(stderr: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_list = false;
    for line in stderr.lines() {
        let t = line.trim();
        if t.starts_with("error:") && t.contains("target") && t.ends_with("failed:") {
            in_list = true;
            continue;
        }
        if in_list {
            match t.strip_prefix('`').and_then(|s| s.strip_suffix('`')) {
                Some(target) => out.push(target.to_string()),
                None => in_list = false,
            }
        }
    }
    // Une seule cible : cargo écrit `error: test failed, to rerun pass `-p kb --lib``.
    if out.is_empty() {
        for line in stderr.lines() {
            if let Some(rest) = line
                .trim()
                .strip_prefix("error: test failed, to rerun pass `")
                && let Some(target) = rest.strip_suffix('`')
            {
                out.push(target.to_string());
            }
        }
    }
    out
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

fn tail(s: &str, n: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    const CLIPPY: &str = r#"{"reason":"compiler-artifact","package_id":"x"}
{"reason":"compiler-message","message":{"message":"unneeded `return` statement","code":{"code":"clippy::needless_return"},"level":"warning","spans":[{"file_name":"crates\\kb\\src\\lib.rs","line_start":42,"is_primary":true}],"rendered":"warning: unneeded `return` statement\n --> crates/kb/src/lib.rs:42:5"}}
{"reason":"compiler-message","message":{"message":"unneeded `return` statement","code":{"code":"clippy::needless_return"},"level":"warning","spans":[{"file_name":"crates\\kb\\src\\lib.rs","line_start":42,"is_primary":true}],"rendered":"dup"}}
{"reason":"compiler-message","message":{"message":"mismatched types","code":{"code":"E0308"},"level":"error","spans":[{"file_name":"audit/src/x.rs","line_start":3,"is_primary":false},{"file_name":"audit/src/x.rs","line_start":7,"is_primary":true}],"rendered":"error[E0308]"}}
{"reason":"compiler-message","message":{"message":"1 warning emitted","code":null,"level":"warning","spans":[],"rendered":"warning: 1 warning emitted"}}
{"reason":"build-finished","success":false}
"#;

    #[test]
    fn clippy_json_is_parsed_deduplicated_and_located() {
        let f = parse_clippy_json(CLIPPY);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].severity, Severity::Warning);
        assert_eq!(
            f[0].summary,
            "[clippy::needless_return] unneeded `return` statement"
        );
        assert_eq!(
            f[0].location,
            Some(FileLoc {
                rel: "crates/kb/src/lib.rs".into(),
                line: Some(42)
            })
        );
        assert_eq!(f[1].severity, Severity::Error);
        assert_eq!(f[1].id, "quality/clippy/E0308/audit/src/x.rs:7");
    }

    #[test]
    fn clippy_warnings_add_blocking_summary() {
        let r = fake_result(CLIPPY, "", Some(101));
        let f = clippy_findings(&r);
        assert!(
            f.iter()
                .any(|x| x.id == "quality/clippy/deny-warnings" && x.severity == Severity::Error)
        );
    }

    const TEST_STDOUT: &str = "
running 3 tests
test a::ok ... ok
test a::bad ... FAILED
test a::worse ... FAILED

failures:
    a::bad
    a::worse

test result: FAILED. 1 passed; 2 failed; 0 ignored

running 1 test
test fine ... ok

test result: ok. 1 passed; 0 failed

running 1 test
test paths_with_spaces ... FAILED

test result: FAILED. 0 passed; 1 failed
";

    const TEST_STDERR: &str = "   Running unittests src\\lib.rs
error: 2 targets failed:
    `-p kb --lib`
    `-p cartouche --test fs_conflict`
";

    #[test]
    fn test_failures_are_grouped_by_target() {
        let r = fake_result(TEST_STDOUT, TEST_STDERR, Some(101));
        let f = test_findings(&r);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].id, "quality/test/p-kb-lib");
        assert_eq!(f[0].detail, "- a::bad\n- a::worse");
        assert_eq!(
            f[1].summary,
            "1 test(s) en échec dans `-p cartouche --test fs_conflict`."
        );
    }

    #[test]
    fn single_failed_target_uses_rerun_line() {
        let stderr = "error: test failed, to rerun pass `-p kb --lib`\n";
        assert_eq!(
            parse_failed_targets(stderr),
            vec!["-p kb --lib".to_string()]
        );
    }

    #[test]
    fn nonzero_without_failed_test_is_reported() {
        let r = fake_result("", "error[E0425]: cannot find value\n", Some(101));
        let f = test_findings(&r);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].id, "quality/test/nonzero");
    }

    #[test]
    fn green_run_has_no_findings() {
        let r = fake_result("test result: ok. 3 passed\n", "", Some(0));
        assert!(test_findings(&r).is_empty());
        assert!(clippy_findings(&fake_result("", "", Some(0))).is_empty());
    }

    #[test]
    fn fmt_check_is_grouped_by_relative_file() {
        let stdout = "Diff in \\\\?\\D:\\Repo\\audit\\src\\lib.rs:42:\n \
-old\n+new\n\
Diff in \\\\?\\D:\\Repo\\audit\\src\\lib.rs:7:\n\
Diff in /home/u/repo/crates/kb/src/tests.rs:108:\n";
        assert_eq!(
            parse_fmt_check(stdout, r"D:\Repo"),
            vec![
                ("audit/src/lib.rs".to_string(), vec![7, 42]),
                ("/home/u/repo/crates/kb/src/tests.rs".to_string(), vec![108]),
            ]
        );
        assert_eq!(
            parse_fmt_check(stdout.lines().last().unwrap(), "/home/u/repo/"),
            vec![("crates/kb/src/tests.rs".to_string(), vec![108])]
        );
        let f = fmt_findings(&fake_result(stdout, "", Some(1)), r"D:\Repo");
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].id, "quality/rustfmt/audit/src/lib.rs");
        assert_eq!(f[0].severity, Severity::Error);
    }

    fn fake_result(stdout: &str, stderr: &str, status: Option<i32>) -> RunResult {
        RunResult {
            tool_output: crate::ToolOutput {
                command: "cargo".into(),
                exit_code: status,
                started_at: String::new(),
                duration_ms: 0,
                archive_rel: None,
            },
            stdout: stdout.into(),
            stderr: stderr.into(),
            status,
            archive_path: None,
        }
    }
}
