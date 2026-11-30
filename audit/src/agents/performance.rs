// SPDX-License-Identifier: GPL-3.0-or-later
//! Agent performance (Palier 3, tranche E). N1 : détecte les benchmarks du
//! workspace via `cargo metadata --no-deps`, les compile (`cargo bench
//! --workspace --no-run`), les exécute (`cargo bench --workspace`) et compare
//! les temps au dernier run archivé sous `<repo>/.audit/`.
//!
//! Optionnel : si aucun crate du workspace ne déclare de cible `bench`,
//! l'agent émet un unique finding `Info` et s'arrête immédiatement.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use serde_json::Value;

use crate::runner::{self, RunOptions};
use crate::{Agent, AgentReport, AuditContext, Finding, Severity};

/// Seuil au-delà duquel un ralentissement relatif par rapport au run précédent
/// est remonté comme `Warning` (15 %).
const REGRESSION_THRESHOLD: f64 = 0.15;

pub struct PerformanceAgent;

impl PerformanceAgent {
    const NAME: &'static str = "performance";
}

impl Agent for PerformanceAgent {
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

        // 1. Détection rapide des cibles `bench` via `cargo metadata --no-deps`.
        let meta_opts = RunOptions {
            agent: Self::NAME,
            cwd: &ctx.repo,
            trace_dir: &ctx.trace_dir,
            slug: "cargo-metadata-benches",
        };
        let meta_res = match runner::run(
            "cargo",
            &["metadata", "--no-deps", "--format-version", "1"],
            &meta_opts,
        ) {
            Ok(r) => r,
            Err(e) => {
                report.findings.push(error_finding(
                    "performance/runner/metadata",
                    "Lancement de cargo metadata impossible.",
                    format!("{e}"),
                    "runner",
                ));
                report.duration_ms = t0.elapsed().as_millis() as u64;
                return report;
            }
        };
        report.tool_outputs.push(meta_res.tool_output.clone());

        let metadata: Value = match serde_json::from_str(&meta_res.stdout) {
            Ok(v) if meta_res.status == Some(0) => v,
            _ => {
                report.findings.push(error_finding(
                    "performance/metadata/failed",
                    "cargo metadata n'a pas produit de JSON exploitable.",
                    tail(&meta_res.stderr, 40),
                    "cargo metadata",
                ));
                report.duration_ms = t0.elapsed().as_millis() as u64;
                return report;
            }
        };

        let benches = detect_bench_targets(&metadata);
        if benches.is_empty() {
            report.findings.push(Finding {
                id: "performance/bench/none".into(),
                severity: Severity::Info,
                category: "performance".into(),
                summary: "Aucun benchmark déclaré dans le workspace (étape ignorée).".into(),
                detail: "Aucune cible `bench` détectée via `cargo metadata --no-deps`.".into(),
                source_tool: "cargo metadata".into(),
                location: None,
            });
            report.duration_ms = t0.elapsed().as_millis() as u64;
            return report;
        }

        // 2. Compilation des benchmarks sans les lancer.
        let build_opts = RunOptions {
            agent: Self::NAME,
            cwd: &ctx.repo,
            trace_dir: &ctx.trace_dir,
            slug: "cargo-bench-no-run",
        };
        match runner::run("cargo", &["bench", "--workspace", "--no-run"], &build_opts) {
            Ok(r) => {
                report.tool_outputs.push(r.tool_output.clone());
                if r.status != Some(0) {
                    report.findings.push(error_finding(
                        "performance/bench/build-failed",
                        "Compilation des benchmarks en échec.",
                        tail(&r.stderr, 40),
                        "cargo bench",
                    ));
                    report.duration_ms = t0.elapsed().as_millis() as u64;
                    return report;
                }
            }
            Err(e) => {
                report.findings.push(error_finding(
                    "performance/runner/build",
                    "Lancement de cargo bench --no-run impossible.",
                    format!("{e}"),
                    "runner",
                ));
                report.duration_ms = t0.elapsed().as_millis() as u64;
                return report;
            }
        }

        // 3. Exécution réelle des benchmarks.
        let run_opts = RunOptions {
            agent: Self::NAME,
            cwd: &ctx.repo,
            trace_dir: &ctx.trace_dir,
            slug: "cargo-bench",
        };
        let bench_res = match runner::run("cargo", &["bench", "--workspace"], &run_opts) {
            Ok(r) => r,
            Err(e) => {
                report.findings.push(error_finding(
                    "performance/runner/bench",
                    "Lancement de cargo bench impossible.",
                    format!("{e}"),
                    "runner",
                ));
                report.duration_ms = t0.elapsed().as_millis() as u64;
                return report;
            }
        };
        report.tool_outputs.push(bench_res.tool_output.clone());
        if bench_res.status != Some(0) {
            report.findings.push(error_finding(
                "performance/bench/failed",
                "cargo bench a échoué.",
                tail(&bench_res.stderr, 40),
                "cargo bench",
            ));
            report.duration_ms = t0.elapsed().as_millis() as u64;
            return report;
        }

        let current = parse_bench_output(&bench_res.stdout);
        let previous = load_previous_measurements(&ctx.repo, &ctx.trace_dir);
        report
            .findings
            .extend(compare_measurements(&current, previous.as_ref()));

        report.duration_ms = t0.elapsed().as_millis() as u64;
        report
    }

    fn refine_level_2(&self, prev: AgentReport, ctx: &AuditContext) -> AgentReport {
        crate::llm::refine_report(prev, ctx)
    }
}

/// Retourne la liste `<crate>/<bench>` des cibles de type `bench` du workspace.
pub(crate) fn detect_bench_targets(metadata: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for pkg in metadata["packages"].as_array().into_iter().flatten() {
        let pkg_name = pkg["name"].as_str().unwrap_or("?");
        for target in pkg["targets"].as_array().into_iter().flatten() {
            let is_bench = target["kind"]
                .as_array()
                .is_some_and(|kinds| kinds.iter().any(|k| k.as_str() == Some("bench")));
            if is_bench && let Some(name) = target["name"].as_str() {
                out.push(format!("{pkg_name}/{name}"));
            }
        }
    }
    out
}

/// Extrait les mesures de `cargo bench` en nanosecondes.
///
/// Gère les deux formats standards Rust :
/// - **Criterion** :
///   `foo/bar  time:   [1.20 µs 1.25 µs 1.30 µs]`
///   (ou le nom seul sur la ligne précédente, suivi d'une ligne indentée `time: [...]`)
/// - **libtest** :
///   `test my_bench ... bench:       1,234 ns/iter (+/- 56)`
pub(crate) fn parse_bench_output(stdout: &str) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    let mut pending_name: Option<String> = None;

    for raw in stdout.lines() {
        let line = raw.trim();
        if line.is_empty() {
            pending_name = None;
            continue;
        }

        // Format libtest : `test <name> ... bench: <N> ns/iter (+/- <M>)`
        if let Some(rest) = line.strip_prefix("test ")
            && let Some((name, after)) = rest.split_once(" ... bench:")
            && let Some(num_str) = after.split_whitespace().next()
        {
            let clean = num_str.replace(',', "");
            if let Ok(ns) = clean.parse::<f64>() {
                out.insert(name.trim().to_string(), ns);
            }
            pending_name = None;
            continue;
        }

        // Format Criterion : `[<name>] time: [<low> <unit> <mid> <unit> <high> <unit>]`
        if let Some((before_time, after_time)) = line.split_once("time:") {
            let name = {
                let inline = before_time.trim();
                if !inline.is_empty() {
                    Some(inline.to_string())
                } else {
                    pending_name.take()
                }
            };
            if let (Some(name), Some(ns)) = (name, parse_criterion_midpoint_ns(after_time)) {
                out.insert(name, ns);
            }
            continue;
        }

        // Ligne candidate pour un nom Criterion multi-ligne (pas de préfixe de statut).
        if !raw.starts_with(' ')
            && !line.starts_with("Benchmarking ")
            && !line.starts_with("Running ")
            && !line.starts_with("Finished ")
            && !line.starts_with("Found ")
            && !line.starts_with("Gnuplot ")
            && !line.contains("change:")
        {
            pending_name = Some(line.to_string());
        }
    }
    out
}

/// Extrait l'estimation centrale (2e paire `<nombre> <unité>`) d'un bloc
/// Criterion `[1.20 µs 1.25 µs 1.30 µs]` et la convertit en nanosecondes.
fn parse_criterion_midpoint_ns(after_time: &str) -> Option<f64> {
    let start = after_time.find('[')?;
    let end = after_time[start + 1..].find(']')?;
    let inner = &after_time[start + 1..start + 1 + end];
    let tokens: Vec<&str> = inner.split_whitespace().collect();
    if tokens.len() < 6 {
        return None;
    }
    let val: f64 = tokens[2].parse().ok()?;
    let mult = unit_to_ns(tokens[3])?;
    Some(val * mult)
}

fn unit_to_ns(unit: &str) -> Option<f64> {
    match unit {
        "ps" => Some(1e-3),
        "ns" => Some(1.0),
        "us" | "µs" | "μs" => Some(1e3),
        "ms" => Some(1e6),
        "s" => Some(1e9),
        _ => None,
    }
}

/// Compare les mesures courantes à celles du run précédent (s'il existe) et
/// produit un finding de synthèse + un `Warning` par régression > 15 %.
pub(crate) fn compare_measurements(
    current: &BTreeMap<String, f64>,
    previous: Option<&BTreeMap<String, f64>>,
) -> Vec<Finding> {
    if current.is_empty() {
        return vec![Finding {
            id: "performance/bench/empty".into(),
            severity: Severity::Info,
            category: "performance".into(),
            summary: "cargo bench a réussi mais aucune mesure reconnue n'a été extraite.".into(),
            detail: "Vérifier l'archive stdout dans `tools/performance/`.".into(),
            source_tool: "cargo bench".into(),
            location: None,
        }];
    }

    let mut out = Vec::new();
    let mut lines = Vec::with_capacity(current.len());

    for (name, &cur_ns) in current {
        if let Some(&prev_ns) = previous.and_then(|p| p.get(name))
            && prev_ns > 0.0
        {
            let ratio = (cur_ns - prev_ns) / prev_ns;
            let pct = ratio * 100.0;
            lines.push(format!("bench: {name} = {cur_ns:.2} ns ({pct:+.1}%)"));
            if ratio > REGRESSION_THRESHOLD {
                out.push(Finding {
                    id: format!("performance/regression/{}", slugify(name)),
                    severity: Severity::Warning,
                    category: "performance".into(),
                    summary: format!(
                        "Régression de {pct:.1}% sur `{name}` ({prev_ns:.2} ns → {cur_ns:.2} ns)."
                    ),
                    detail: format!(
                        "Seuil d'alerte : +{:.0}%. Comparé au dernier run dans `.audit/`.",
                        REGRESSION_THRESHOLD * 100.0
                    ),
                    source_tool: "cargo bench".into(),
                    location: None,
                });
            }
        } else {
            lines.push(format!("bench: {name} = {cur_ns:.2} ns"));
        }
    }

    out.push(Finding {
        id: "performance/bench/summary".into(),
        severity: Severity::Info,
        category: "performance".into(),
        summary: format!("{} benchmark(s) mesuré(s).", current.len()),
        detail: lines.join("\n"),
        source_tool: "cargo bench".into(),
        location: None,
    });
    out
}

/// Relit les mesures du dernier `run.json` valide dans `<repo>/.audit/`
/// (hors `current_trace_dir`).
fn load_previous_measurements(
    repo: &Path,
    current_trace_dir: &Path,
) -> Option<BTreeMap<String, f64>> {
    let audit_root = repo.join(".audit");
    let entries = std::fs::read_dir(&audit_root).ok()?;
    let cur_canon = std::fs::canonicalize(current_trace_dir).ok();

    let mut dirs: Vec<_> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n != "latest"))
        .filter(|p| {
            let p_canon = std::fs::canonicalize(p).ok();
            p_canon != cur_canon && p != current_trace_dir
        })
        .collect();
    // Les noms de dossiers sont horodatés ISO-8601 : tri lexicographique décroissant.
    dirs.sort();
    dirs.reverse();

    for dir in dirs {
        let run_json = dir.join("run.json");
        let Ok(raw) = std::fs::read_to_string(&run_json) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        if let Some(m) = extract_measurements_from_run(&val)
            && !m.is_empty()
        {
            return Some(m);
        }
    }
    None
}

fn extract_measurements_from_run(run: &Value) -> Option<BTreeMap<String, f64>> {
    let reports = run["reports"].as_array()?;
    let perf = reports
        .iter()
        .find(|r| r["agent"].as_str() == Some("performance"))?;
    let summary = perf["findings"]
        .as_array()?
        .iter()
        .find(|f| f["id"].as_str() == Some("performance/bench/summary"))?;
    let detail = summary["detail"].as_str()?;
    let mut map = BTreeMap::new();
    for line in detail.lines() {
        if let Some(rest) = line.strip_prefix("bench: ")
            && let Some((name, val_part)) = rest.split_once(" = ")
            && let Some(num_str) = val_part.split_whitespace().next()
            && let Ok(ns) = num_str.parse::<f64>()
        {
            map.insert(name.to_string(), ns);
        }
    }
    Some(map)
}

fn error_finding(id: &str, summary: &str, detail: String, tool: &str) -> Finding {
    Finding {
        id: id.into(),
        severity: Severity::Error,
        category: "performance".into(),
        summary: summary.into(),
        detail,
        source_tool: tool.into(),
        location: None,
    }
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
    lines[lines.len().saturating_sub(n)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    #[test]
    fn detects_bench_targets_in_metadata() {
        let meta = json!({
            "packages": [
                {"name": "app", "targets": [{"name": "app", "kind": ["bin"]}]},
                {"name": "texlog", "targets": [
                    {"name": "texlog", "kind": ["lib"]},
                    {"name": "parse_bench", "kind": ["bench"]}
                ]}
            ]
        });
        assert_eq!(detect_bench_targets(&meta), vec!["texlog/parse_bench"]);
        let none =
            json!({"packages": [{"name": "app", "targets": [{"name": "app", "kind": ["lib"]}]}]});
        assert!(detect_bench_targets(&none).is_empty());
    }

    #[test]
    fn parses_criterion_and_libtest_outputs() {
        let stdout = "\
Benchmarking parse/small
parse/small             time:   [1.20 µs 1.25 µs 1.30 µs]
                        change: [-1.0% +0.2% +1.4%]

parse/large
                        time:   [2.00 ms 2.50 ms 3.00 ms]
test legacy_bench ... bench:       1,234 ns/iter (+/- 56)
";
        let m = parse_bench_output(stdout);
        assert_eq!(m.len(), 3);
        assert!((m["parse/small"] - 1250.0).abs() < 1e-6);
        assert!((m["parse/large"] - 2_500_000.0).abs() < 1e-6);
        assert!((m["legacy_bench"] - 1234.0).abs() < 1e-6);
    }

    #[test]
    fn flags_regression_above_threshold_and_keeps_summary() {
        let prev = BTreeMap::from([("fast".into(), 100.0), ("slow".into(), 100.0)]);
        let cur = BTreeMap::from([("fast".into(), 105.0), ("slow".into(), 130.0)]);
        let f = compare_measurements(&cur, Some(&prev));
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].id, "performance/regression/slow");
        assert_eq!(f[0].severity, Severity::Warning);
        assert_eq!(f[1].id, "performance/bench/summary");
        assert!(f[1].detail.contains("bench: slow = 130.00 ns (+30.0%)"));
        // Relisible par le parseur de run précédent.
        let fake_run = json!({
            "reports": [{"agent": "performance", "findings": [f[1]]}]
        });
        let roundtrip = extract_measurements_from_run(&fake_run).unwrap();
        assert!((roundtrip["slow"] - 130.0).abs() < 1e-6);
        assert!((roundtrip["fast"] - 105.0).abs() < 1e-6);
    }
}
