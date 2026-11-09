// SPDX-License-Identifier: GPL-3.0-or-later
//! Conversion des entrées du parseur en `Diagnostic` du contrat (LOG-07, CMP-14).

use std::path::{Path, PathBuf};

use crate::ipc::types::*;

/// Résout un chemin de journal relativement au dossier de la racine, puis en `FileLoc`.
pub fn resolve_file(project_dir: &Path, root_dir: &Path, out_dir: &Path, raw: &str) -> FileLoc {
    let norm = texlog::normalize_log_path(raw);
    let p = PathBuf::from(&norm);
    let abs = if p.is_absolute() || (norm.len() >= 2 && norm.as_bytes()[1] == b':') {
        p
    } else {
        // Les journaux de Biber/BibTeX citent parfois des fichiers relatifs à outDir.
        let cand = root_dir.join(&p);
        if cand.exists() || !out_dir.join(&p).exists() {
            cand
        } else {
            out_dir.join(&p)
        }
    };
    let abs = normalize_abs(&abs);
    let rel = crate::files::paths::to_rel(project_dir, &abs);
    // Casse réelle du disque sous Windows.
    let rel = rel.map(|r| {
        if cfg!(windows) {
            real_case(project_dir, &r).unwrap_or(r)
        } else {
            r
        }
    });
    FileLoc {
        rel,
        abs: crate::files::paths::display_abs(&abs),
    }
}

fn normalize_abs(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn real_case(root: &Path, rel: &str) -> Option<String> {
    let mut cur = root.to_path_buf();
    let mut parts = Vec::new();
    for seg in rel.split('/') {
        let found = std::fs::read_dir(&cur)
            .ok()?
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .find(|n| n.eq_ignore_ascii_case(seg))?;
        cur.push(&found);
        parts.push(found);
    }
    Some(parts.join("/"))
}

pub fn counts(d: &[Diagnostic]) -> DiagnosticCounts {
    let mut c = DiagnosticCounts::default();
    for x in d {
        match x.severity {
            Severity::Error => c.errors += 1,
            Severity::Warning => c.warnings += 1,
            Severity::Badbox => c.bad_boxes += 1,
            Severity::Info => c.infos += 1,
        }
    }
    c
}

/// Convertit, déduplique (fichier, ligne, message) et trie par fichier puis ligne.
pub fn convert(
    entries: Vec<texlog::LogEntry>,
    project_dir: &Path,
    root_dir: &Path,
    out_dir: &Path,
    root_rel: &str,
) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::with_capacity(entries.len());
    let mut seen = std::collections::HashSet::new();
    for (i, e) in entries.into_iter().enumerate() {
        let file = e
            .file
            .as_deref()
            .map(|f| resolve_file(project_dir, root_dir, out_dir, f));
        // Les messages latexmk sans fichier sont rattachés à la racine s'ils sont des erreurs.
        let key = (
            file.as_ref().map(|f| f.abs.to_lowercase()),
            e.line,
            e.message.clone(),
        );
        if !seen.insert(key) {
            continue;
        }
        out.push(Diagnostic {
            id: format!("d{i}"),
            severity: e.severity,
            code: e.code,
            file,
            line: e.line,
            end_line: e.end_line,
            message: e.message,
            detail: e.detail,
            command: e.command,
            package: e.package,
            log_line: e.log_line,
            raw: e.raw,
            source: e.source,
        });
    }
    let _ = root_rel;
    out.sort_by(|a, b| {
        let fa = a
            .file
            .as_ref()
            .map(|f| f.rel.clone().unwrap_or_else(|| f.abs.clone()));
        let fb = b
            .file
            .as_ref()
            .map(|f| f.rel.clone().unwrap_or_else(|| f.abs.clone()));
        match (&fa, &fb) {
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (Some(_), None) => std::cmp::Ordering::Less,
            _ => fa
                .cmp(&fb)
                .then(a.line.unwrap_or(u32::MAX).cmp(&b.line.unwrap_or(u32::MAX))),
        }
    });
    for (i, d) in out.iter_mut().enumerate() {
        d.id = format!("d{i}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_and_sort() {
        let d = tempfile::tempdir().unwrap();
        let proj = dunce::canonicalize(d.path()).unwrap();
        std::fs::create_dir_all(proj.join("Mémoire 2026/chapitres")).unwrap();
        let root_dir = proj.join("Mémoire 2026");
        let f = resolve_file(
            &proj,
            &root_dir,
            &root_dir.join(".build"),
            "./chapitres\\chapitre 1.tex",
        );
        assert_eq!(
            f.rel.as_deref(),
            Some("Mémoire 2026/chapitres/chapitre 1.tex")
        );
        assert!(!f.abs.starts_with("\\\\?\\"));
        let f = resolve_file(
            &proj,
            &root_dir,
            &root_dir.join(".build"),
            "/usr/share/texmf/article.cls",
        );
        assert_eq!(f.rel, None);
        let mk = |file: Option<&str>, line: Option<u32>, msg: &str| texlog::LogEntry {
            severity: Severity::Error,
            code: DiagnosticCode::Other,
            file: file.map(String::from),
            line,
            end_line: None,
            message: msg.into(),
            detail: None,
            command: None,
            package: None,
            log_line: 1,
            raw: msg.into(),
            source: DiagnosticSource::Latex,
        };
        let v = convert(
            vec![
                mk(Some("b.tex"), Some(3), "x"),
                mk(None, None, "global"),
                mk(Some("a.tex"), Some(9), "y"),
                mk(Some("./a.tex"), Some(9), "y"),
                mk(Some("a.tex"), Some(2), "z"),
            ],
            &proj,
            &root_dir,
            &root_dir.join(".build"),
            "Mémoire 2026/main.tex",
        );
        let order: Vec<(Option<u32>, &str)> =
            v.iter().map(|d| (d.line, d.message.as_str())).collect();
        assert_eq!(
            order,
            vec![
                (Some(2), "z"),
                (Some(9), "y"),
                (Some(3), "x"),
                (None, "global")
            ]
        );
        assert_eq!(v[0].id, "d0");
        assert_eq!(counts(&v).errors, 4);
    }

    #[test]
    fn cp1252_log_keeps_accented_path() {
        // Journal d'un ancien MiKTeX écrit en Windows-1252 (é = E9) : le chemin du
        // diagnostic doit correspondre au fichier réel, sans U+FFFD (M-4).
        let d = tempfile::tempdir().unwrap();
        let proj = dunce::canonicalize(d.path()).unwrap();
        std::fs::create_dir_all(proj.join("chapitres")).unwrap();
        std::fs::write(proj.join("chapitres/Mémoire.tex"), "x").unwrap();
        let log: &[u8] = b"This is pdfTeX, Version 3.141592653-2.6-1.40.21 (MiKTeX 2.9)\n\
**main.tex\n\
(./main.tex\n\
LaTeX2e <2020-02-02>\n\
(./chapitres/M\xE9moire.tex\n\
! Undefined control sequence.\n\
l.3 Texte \\foo\n\
              bar\n\
) [1] )\n";
        let text = crate::files::textfile::decode_tool_output(log);
        let parsed = texlog::parse_log(&text, &texlog::LogContext::tex());
        let v = convert(
            parsed.entries,
            &proj,
            &proj,
            &proj.join(".build"),
            "main.tex",
        );
        let diag = v
            .iter()
            .find(|d| d.severity == Severity::Error)
            .expect("erreur attendue");
        let f = diag.file.as_ref().expect("fichier attendu");
        assert_eq!(f.rel.as_deref(), Some("chapitres/Mémoire.tex"));
        assert!(f.abs.contains("Mémoire.tex"), "{}", f.abs);
        assert_eq!(diag.line, Some(3));
    }
}
