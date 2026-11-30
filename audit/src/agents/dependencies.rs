// SPDX-License-Identifier: GPL-3.0-or-later
//! Agent dépendances (Palier 3, tranche D). N1 : `cargo metadata` croisé
//! avec les fiches `dependency` de la base de connaissances (Palier 2).
//! Pas d'appel LLM ici.
//!
//! Source : `cargo metadata --format-version 1` (JSON, graphe résolu) plutôt
//! que la sortie texte de `cargo tree` : on y lit sans regex la version
//! effectivement résolue et la licence de chaque crate.
//!
//! Périmètre : les dépendances **directes** (normales et de build, hors
//! chemins internes au workspace) des membres du workspace. Le graphe
//! complet, toutes plateformes confondues, compte des centaines de paquets
//! dont des dizaines en double : les signaler tous serait du bruit.
//!
//! Contrôles toujours actifs :
//! - `dependencies/req-mismatch` (Warning) : une même crate déclarée avec
//!   des contraintes différentes par deux membres du workspace ;
//! - `dependencies/duplicate` (Info) : une dépendance directe présente en
//!   plusieurs versions dans le graphe résolu.
//!
//! Contrôles avec `--kb` (fiches `source_kind = dependency`) :
//! - `dependencies/sheet/missing` (Warning, consolidé) : crates sans fiche ;
//! - `dependencies/sheet/license` (Warning) : licence de la fiche ≠ licence
//!   déclarée par la crate ;
//! - `dependencies/sheet/version` (Info) : `version_pinned` ≠ version résolue ;
//! - `dependencies/sheet/rejected` (Warning) : fiche `decision: rejeté` mais
//!   crate toujours utilisée ;
//! - `dependencies/sheet/incomplete` (Info) : champs obligatoires absents ;
//! - `dependencies/sheet/orphan` (Info) : fiche `kind: crate` d'une crate qui
//!   n'est plus une dépendance directe.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::time::Instant;

use kb::{DocMeta, Kb};
use serde_json::Value;

use crate::runner::{self, RunOptions};
use crate::{Agent, AgentReport, AuditContext, Finding, Severity};

pub struct DependenciesAgent;

impl DependenciesAgent {
    const NAME: &'static str = "dependencies";
}

/// Champs obligatoires du front-matter d'une fiche (spec Palier 2,
/// §Fiches dépendances).
pub(crate) const REQUIRED_FIELDS: &[&str] = &[
    "name",
    "kind",
    "version_pinned",
    "license",
    "upstream",
    "repo",
    "maintained",
    "last_release_at",
    "alternatives",
    "security_notes",
    "performance_notes",
    "licensing_fit",
    "risks",
    "our_use",
    "decision",
];

impl Agent for DependenciesAgent {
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

        let opts = RunOptions {
            agent: Self::NAME,
            cwd: &ctx.repo,
            trace_dir: &ctx.trace_dir,
            slug: "cargo-metadata",
        };
        let result = match runner::run("cargo", &["metadata", "--format-version", "1"], &opts) {
            Ok(r) => r,
            Err(e) => {
                report.findings.push(error_finding(
                    "dependencies/runner/error",
                    "Lancement de cargo metadata impossible.",
                    format!("{e}"),
                ));
                report.duration_ms = t0.elapsed().as_millis() as u64;
                return report;
            }
        };
        report.tool_outputs.push(result.tool_output.clone());

        let metadata: Value = match serde_json::from_str(&result.stdout) {
            Ok(v) if result.status == Some(0) => v,
            _ => {
                report.findings.push(error_finding(
                    "dependencies/cargo-metadata/failed",
                    "cargo metadata n'a pas produit de JSON exploitable.",
                    tail(&result.stderr, 40),
                ));
                report.duration_ms = t0.elapsed().as_millis() as u64;
                return report;
            }
        };

        let sheets = match &ctx.kb_path {
            None => {
                report.findings.push(Finding {
                    id: "dependencies/kb/none".into(),
                    severity: Severity::Info,
                    category: "dependency".into(),
                    summary: "Aucune base de connaissances fournie : contrôles des fiches ignorés."
                        .into(),
                    detail: "Relancer avec `--kb <chemin vers la base SQLite>` pour croiser les \
dépendances avec les fiches `dependencies/*.md` ingérées."
                        .into(),
                    source_tool: "kb".into(),
                    location: None,
                });
                None
            }
            Some(path) => match load_sheets(path) {
                Ok(s) => Some(s),
                Err(msg) => {
                    report.findings.push(Finding {
                        id: "dependencies/kb/unreadable".into(),
                        severity: Severity::Warning,
                        category: "dependency".into(),
                        summary: "Base de connaissances illisible : contrôles des fiches ignorés."
                            .into(),
                        detail: msg,
                        source_tool: "kb".into(),
                        location: None,
                    });
                    None
                }
            },
        };

        report
            .findings
            .extend(analyze(&metadata, sheets.as_deref()));
        report.duration_ms = t0.elapsed().as_millis() as u64;
        report
    }

    fn refine_level_2(&self, prev: AgentReport, ctx: &AuditContext) -> AgentReport {
        crate::llm::refine_report(prev, ctx)
    }
}

/// N'ouvre jamais une base inexistante : `Kb::open` la créerait vide.
fn load_sheets(path: &Path) -> Result<Vec<DocMeta>, String> {
    if !path.is_file() {
        return Err(format!("{} n'existe pas.", path.display()));
    }
    let kb = Kb::open(path).map_err(|e| format!("ouverture de {} : {e}", path.display()))?;
    kb.meta_by_source_kind("dependency")
        .map_err(|e| format!("lecture des fiches : {e}"))
}

// ---------------------------------------------------------------------------
// Analyse pure (testable sans cargo ni base)
// ---------------------------------------------------------------------------

/// Dépendance directe d'un membre du workspace, résolue.
#[derive(Debug, Clone)]
struct DirectDep {
    member: String,
    req: String,
    version: Option<String>,
    license: Option<String>,
}

pub(crate) fn analyze(metadata: &Value, sheets: Option<&[DocMeta]>) -> Vec<Finding> {
    let packages: HashMap<&str, &Value> = metadata["packages"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| Some((p["id"].as_str()?, p)))
                .collect()
        })
        .unwrap_or_default();
    let resolve: HashMap<&str, &Value> = metadata["resolve"]["nodes"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|n| Some((n["id"].as_str()?, n)))
                .collect()
        })
        .unwrap_or_default();
    let members: Vec<&str> = metadata["workspace_members"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    // crate -> déclarations directes (une par membre).
    let mut direct: BTreeMap<String, Vec<DirectDep>> = BTreeMap::new();
    for member_id in &members {
        let Some(pkg) = packages.get(member_id) else {
            continue;
        };
        let member_name = pkg["name"].as_str().unwrap_or("?").to_string();
        // Version résolue de chaque dépendance de ce membre, par nom de crate.
        let mut resolved: HashMap<&str, &Value> = HashMap::new();
        if let Some(deps) = resolve.get(member_id).and_then(|n| n["deps"].as_array()) {
            for d in deps {
                if let Some(p) = d["pkg"].as_str().and_then(|id| packages.get(id))
                    && let Some(name) = p["name"].as_str()
                {
                    resolved.insert(name, p);
                }
            }
        }
        for dep in pkg["dependencies"].as_array().into_iter().flatten() {
            // Chemins internes (source nulle) : membres du workspace, ignorés.
            if dep["source"].is_null() {
                continue;
            }
            // Dépendances de développement hors périmètre.
            if dep["kind"].as_str() == Some("dev") {
                continue;
            }
            let Some(name) = dep["name"].as_str() else {
                continue;
            };
            let target = resolved.get(name);
            let entry = DirectDep {
                member: member_name.clone(),
                req: dep["req"].as_str().unwrap_or("*").to_string(),
                version: target
                    .and_then(|p| p["version"].as_str())
                    .map(str::to_string),
                license: target
                    .and_then(|p| p["license"].as_str())
                    .map(str::to_string),
            };
            let list = direct.entry(name.to_string()).or_default();
            // Un membre peut déclarer la même crate en normal et en build :
            // une seule entrée par membre.
            if !list.iter().any(|d| d.member == entry.member) {
                list.push(entry);
            }
        }
    }

    // Toutes les versions présentes dans le graphe résolu, par crate.
    let mut versions_in_graph: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for id in resolve.keys() {
        if let Some(p) = packages.get(id)
            && let (Some(n), Some(v)) = (p["name"].as_str(), p["version"].as_str())
        {
            versions_in_graph.entry(n).or_default().insert(v);
        }
    }

    let mut out = Vec::new();

    for (name, decls) in &direct {
        let reqs: BTreeSet<&str> = decls.iter().map(|d| d.req.as_str()).collect();
        if reqs.len() > 1 {
            out.push(Finding {
                id: format!("dependencies/req-mismatch/{name}"),
                severity: Severity::Warning,
                category: "dependency".into(),
                summary: format!(
                    "`{name}` est déclarée avec des contraintes différentes selon le membre."
                ),
                detail: decls
                    .iter()
                    .map(|d| format!("- {} : {}", d.member, d.req))
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\nAligner via `[workspace.dependencies]` et `{ workspace = true }`.",
                source_tool: "cargo metadata".into(),
                location: None,
            });
        }
        if let Some(vs) = versions_in_graph.get(name.as_str())
            && vs.len() > 1
        {
            out.push(Finding {
                id: format!("dependencies/duplicate/{name}"),
                severity: Severity::Info,
                category: "dependency".into(),
                summary: format!(
                    "`{name}` est présente en {} versions dans le graphe : {}.",
                    vs.len(),
                    vs.iter().copied().collect::<Vec<_>>().join(", ")
                ),
                detail: format!(
                    "Voir `cargo tree -i {name}@<version>` pour l'origine de chaque version."
                ),
                source_tool: "cargo metadata".into(),
                location: None,
            });
        }
    }

    if let Some(sheets) = sheets {
        out.extend(check_sheets(&direct, sheets));
    }
    out
}

fn check_sheets(direct: &BTreeMap<String, Vec<DirectDep>>, sheets: &[DocMeta]) -> Vec<Finding> {
    let mut out = Vec::new();
    // Nom de la fiche : champ `name`, sinon nom du fichier sans extension.
    let sheet_name = |s: &DocMeta| -> String {
        s.get("name").map(str::to_string).unwrap_or_else(|| {
            let file = s.source_path.rsplit(['/', '\\']).next().unwrap_or("");
            file.strip_suffix(".md").unwrap_or(file).to_string()
        })
    };
    let by_name: HashMap<String, &DocMeta> = sheets.iter().map(|s| (sheet_name(s), s)).collect();

    // Crates sans fiche, consolidées.
    let missing: Vec<&str> = direct
        .keys()
        .filter(|n| !by_name.contains_key(n.as_str()))
        .map(String::as_str)
        .collect();
    if !missing.is_empty() {
        out.push(Finding {
            id: "dependencies/sheet/missing".into(),
            severity: Severity::Warning,
            category: "dependency".into(),
            summary: format!(
                "{} dépendance(s) directe(s) sans fiche dans la base de connaissances.",
                missing.len()
            ),
            detail: missing
                .iter()
                .map(|n| format!("- {n}"))
                .collect::<Vec<_>>()
                .join("\n"),
            source_tool: "kb".into(),
            location: None,
        });
    }

    for (name, decls) in direct {
        let Some(sheet) = by_name.get(name.as_str()) else {
            continue;
        };
        let path = &sheet.source_path;
        let actual = &decls[0];

        if let (Some(fiche), Some(real)) = (sheet.get("license"), actual.license.as_deref())
            && normalize_license(fiche) != normalize_license(real)
        {
            out.push(Finding {
                id: format!("dependencies/sheet/license/{name}"),
                severity: Severity::Warning,
                category: "dependency".into(),
                summary: format!(
                    "Licence divergente pour `{name}` : fiche « {fiche} », crate « {real} »."
                ),
                detail: format!(
                    "Fiche : {path}. Mettre la fiche à jour ou revoir `licensing_fit`."
                ),
                source_tool: "kb".into(),
                location: None,
            });
        }

        let resolved: BTreeSet<&str> = decls.iter().filter_map(|d| d.version.as_deref()).collect();
        if let Some(pinned) = sheet.get("version_pinned")
            && !resolved.is_empty()
            && !resolved.contains(pinned)
        {
            out.push(Finding {
                id: format!("dependencies/sheet/version/{name}"),
                severity: Severity::Info,
                category: "dependency".into(),
                summary: format!(
                    "Fiche `{name}` obsolète : version_pinned {pinned}, résolue {}.",
                    resolved.iter().copied().collect::<Vec<_>>().join(", ")
                ),
                detail: format!("Fiche : {path}."),
                source_tool: "kb".into(),
                location: None,
            });
        }

        if let Some(decision) = sheet.get("decision")
            && is_rejected(decision)
        {
            out.push(Finding {
                id: format!("dependencies/sheet/rejected/{name}"),
                severity: Severity::Warning,
                category: "dependency".into(),
                summary: format!(
                    "`{name}` est marquée « {decision} » dans sa fiche mais reste utilisée."
                ),
                detail: format!(
                    "Utilisée par : {}. Fiche : {path}.",
                    decls
                        .iter()
                        .map(|d| d.member.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                source_tool: "kb".into(),
                location: None,
            });
        }
    }

    for sheet in sheets {
        let name = sheet_name(sheet);
        let absent: Vec<&str> = REQUIRED_FIELDS
            .iter()
            .copied()
            .filter(|k| sheet.get(k).is_none_or(|v| v.trim().is_empty()))
            .collect();
        if !absent.is_empty() {
            out.push(Finding {
                id: format!("dependencies/sheet/incomplete/{name}"),
                severity: Severity::Info,
                category: "dependency".into(),
                summary: format!(
                    "Fiche `{name}` incomplète : {} champ(s) manquant(s).",
                    absent.len()
                ),
                detail: format!(
                    "Fiche : {}. Manquants : {}.",
                    sheet.source_path,
                    absent.join(", ")
                ),
                source_tool: "kb".into(),
                location: None,
            });
        }
        let is_crate = sheet.get("kind").is_none_or(|k| k == "crate");
        if is_crate && !direct.contains_key(&name) {
            out.push(Finding {
                id: format!("dependencies/sheet/orphan/{name}"),
                severity: Severity::Info,
                category: "dependency".into(),
                summary: format!("Fiche `{name}` sans dépendance directe correspondante."),
                detail: format!(
                    "Fiche : {}. Crate retirée, transitive seulement, ou fiche mal nommée.",
                    sheet.source_path
                ),
                source_tool: "kb".into(),
                location: None,
            });
        }
    }
    out
}

/// `MIT/Apache-2.0` (ancienne notation) ≡ `MIT OR Apache-2.0`. Comparaison
/// insensible à la casse et aux espaces.
fn normalize_license(s: &str) -> String {
    s.replace('/', " OR ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_uppercase()
}

fn is_rejected(decision: &str) -> bool {
    let d = decision.trim().to_lowercase();
    d == "rejeté" || d == "rejete" || d == "rejected"
}

fn error_finding(id: &str, summary: &str, detail: String) -> Finding {
    Finding {
        id: id.into(),
        severity: Severity::Error,
        category: "dependency".into(),
        summary: summary.into(),
        detail,
        source_tool: "cargo metadata".into(),
        location: None,
    }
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

    const REG: &str = "registry+https://github.com/rust-lang/crates.io-index";

    /// Workspace minimal : `app` et `lib` dépendent de `serde` avec des
    /// contraintes différentes ; `app` dépend de `old` (fiche rejetée) ;
    /// `regex` est présente en deux versions dans le graphe ; `lib` dépend
    /// de `app` par chemin (ignoré) et de `tempfile` en dev (ignoré).
    fn metadata() -> Value {
        json!({
            "workspace_members": ["app-id", "lib-id"],
            "packages": [
                {"id": "app-id", "name": "app", "version": "0.1.0", "license": "GPL-3.0-or-later",
                 "dependencies": [
                    {"name": "serde", "source": REG, "req": "^1", "kind": null},
                    {"name": "old", "source": REG, "req": "^0.3", "kind": null},
                    {"name": "regex", "source": REG, "req": "^1.10", "kind": "build"}
                 ]},
                {"id": "lib-id", "name": "lib", "version": "0.1.0", "license": "GPL-3.0-or-later",
                 "dependencies": [
                    {"name": "serde", "source": REG, "req": "^1.0.200", "kind": null},
                    {"name": "app", "source": null, "req": "*", "kind": null},
                    {"name": "tempfile", "source": REG, "req": "^3", "kind": "dev"}
                 ]},
                {"id": "serde-id", "name": "serde", "version": "1.0.228", "license": "MIT OR Apache-2.0", "dependencies": []},
                {"id": "old-id", "name": "old", "version": "0.3.1", "license": "MIT", "dependencies": []},
                {"id": "regex-new", "name": "regex", "version": "1.11.0", "license": "MIT/Apache-2.0", "dependencies": []},
                {"id": "regex-old", "name": "regex", "version": "0.2.11", "license": "MIT/Apache-2.0", "dependencies": []},
                {"id": "tempfile-id", "name": "tempfile", "version": "3.0.0", "license": "MIT", "dependencies": []}
            ],
            "resolve": {"nodes": [
                {"id": "app-id", "deps": [
                    {"name": "serde", "pkg": "serde-id"},
                    {"name": "old", "pkg": "old-id"},
                    {"name": "regex", "pkg": "regex-new"}
                ]},
                {"id": "lib-id", "deps": [
                    {"name": "serde", "pkg": "serde-id"},
                    {"name": "app", "pkg": "app-id"},
                    {"name": "tempfile", "pkg": "tempfile-id"}
                ]},
                {"id": "serde-id", "deps": []},
                {"id": "old-id", "deps": [{"name": "regex", "pkg": "regex-old"}]},
                {"id": "regex-new", "deps": []},
                {"id": "regex-old", "deps": []},
                {"id": "tempfile-id", "deps": []}
            ]}
        })
    }

    fn sheet(path: &str, pairs: &[(&str, &str)]) -> DocMeta {
        DocMeta {
            source_path: path.into(),
            meta: pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }

    fn full(name: &str, overrides: &[(&str, &str)]) -> DocMeta {
        let mut pairs: Vec<(&str, &str)> = REQUIRED_FIELDS
            .iter()
            .map(|k| (*k, if *k == "kind" { "crate" } else { "x" }))
            .collect();
        for (k, v) in overrides.iter().chain(&[("name", name)]) {
            pairs.retain(|(pk, _)| pk != k);
            pairs.push((k, v));
        }
        sheet(&format!("{name}.md"), &pairs)
    }

    fn ids(f: &[Finding]) -> Vec<&str> {
        let mut v: Vec<&str> = f.iter().map(|x| x.id.as_str()).collect();
        v.sort_unstable();
        v
    }

    #[test]
    fn without_kb_only_alignment_checks_run() {
        let f = analyze(&metadata(), None);
        assert_eq!(
            ids(&f),
            vec![
                "dependencies/duplicate/regex",
                "dependencies/req-mismatch/serde"
            ]
        );
        let mismatch = f.iter().find(|x| x.id.ends_with("serde")).unwrap();
        assert_eq!(mismatch.severity, Severity::Warning);
        assert!(mismatch.detail.contains("- app : ^1\n- lib : ^1.0.200"));
        let dup = f.iter().find(|x| x.id.ends_with("regex")).unwrap();
        assert_eq!(
            dup.summary,
            "`regex` est présente en 2 versions dans le graphe : 0.2.11, 1.11.0."
        );
    }

    #[test]
    fn sheets_are_cross_checked() {
        let sheets = vec![
            // Licence équivalente (notation `/`) et version à jour : rien.
            full(
                "regex",
                &[
                    ("license", "MIT OR Apache-2.0"),
                    ("version_pinned", "1.11.0"),
                ],
            ),
            // Licence divergente + version obsolète.
            full(
                "serde",
                &[("license", "MIT"), ("version_pinned", "1.0.100")],
            ),
            // Rejetée mais utilisée, et incomplète.
            sheet(
                "deps/old.md",
                &[("name", "old"), ("license", "MIT"), ("decision", "rejeté")],
            ),
            // Orpheline (nom tiré du fichier, kind absent = crate).
            full("tokio", &[]),
            // Outil non-crate : jamais orphelin.
            full("latexmk", &[("kind", "tool")]),
        ];
        let f = analyze(&metadata(), Some(&sheets));
        assert_eq!(
            ids(&f),
            vec![
                "dependencies/duplicate/regex",
                "dependencies/req-mismatch/serde",
                "dependencies/sheet/incomplete/old",
                "dependencies/sheet/license/serde",
                "dependencies/sheet/orphan/tokio",
                "dependencies/sheet/rejected/old",
                "dependencies/sheet/version/serde",
            ]
        );
        let inc = f.iter().find(|x| x.id.contains("incomplete")).unwrap();
        assert!(inc.detail.contains("Manquants : kind, version_pinned,"));
    }

    #[test]
    fn missing_sheets_are_consolidated() {
        let f = analyze(
            &metadata(),
            Some(&[full(
                "serde",
                &[
                    ("license", "MIT OR Apache-2.0"),
                    ("version_pinned", "1.0.228"),
                ],
            )]),
        );
        let missing = f
            .iter()
            .find(|x| x.id == "dependencies/sheet/missing")
            .unwrap();
        assert_eq!(missing.severity, Severity::Warning);
        assert_eq!(missing.detail, "- old\n- regex");
        assert!(
            !f.iter()
                .any(|x| x.id.contains("tempfile") || x.id.ends_with("/app"))
        );
    }

    #[test]
    fn license_normalization() {
        assert_eq!(
            normalize_license("MIT/Apache-2.0"),
            normalize_license("mit OR  apache-2.0")
        );
        assert_ne!(
            normalize_license("MIT"),
            normalize_license("MIT OR Apache-2.0")
        );
    }
}
