// SPDX-License-Identifier: GPL-3.0-or-later
//! Recherche et remplacement dans le projet (SRC-01 à SRC-03) : `ignore` + `regex`,
//! tampons sales à la place du disque, colonnes UTF-16, aperçu de 200 caractères.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use globset::{Glob, GlobSet, GlobSetBuilder};
use regex::{Regex, RegexBuilder};
use tokio_util::sync::CancellationToken;

use crate::files::selfwrites::SelfWrites;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::types::*;

pub const PREVIEW_MAX: usize = 200;
pub const MAX_RESULTS: u32 = 20_000;

pub fn build_regex(req: &SearchReq) -> Result<Regex, IpcError> {
    if req.query.is_empty() {
        return Err(IpcError::invalid("Recherche vide."));
    }
    let mut pat = if req.is_regex {
        req.query.clone()
    } else {
        regex::escape(&req.query)
    };
    if req.whole_word {
        pat = format!(r"\b(?:{pat})\b");
    }
    RegexBuilder::new(&pat)
        .case_insensitive(!req.case_sensitive)
        .multi_line(true)
        .size_limit(50 * 1024 * 1024)
        .build()
        .map_err(|e| {
            IpcError::new(
                ErrorCode::InvalidArgument,
                format!("Expression régulière invalide : {e}"),
            )
        })
}

pub fn globset(patterns: &[String]) -> Result<Option<GlobSet>, IpcError> {
    if patterns.is_empty() {
        return Ok(None);
    }
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        b.add(
            Glob::new(p).map_err(|e| IpcError::invalid(format!("Motif invalide « {p} » : {e}")))?,
        );
    }
    b.build()
        .map(Some)
        .map_err(|e| IpcError::invalid(e.to_string()))
}

fn utf16_len(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}

/// Correspondances d'un texte (normalisé en `\n`).
pub fn find_matches(text: &str, re: &Regex, limit: usize) -> Vec<SearchMatch> {
    let mut out = Vec::new();
    let mut line_starts = vec![0usize];
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            line_starts.push(i + 1);
        }
    }
    for m in re.find_iter(text) {
        if out.len() >= limit {
            break;
        }
        if m.as_str().is_empty() {
            continue;
        }
        let li = match line_starts.binary_search(&m.start()) {
            Ok(i) => i,
            Err(i) => i - 1,
        };
        let ls = line_starts[li];
        let le = text[ls..].find('\n').map(|x| ls + x).unwrap_or(text.len());
        let line = &text[ls..le];
        let col_b = m.start() - ls;
        let end_b = m.end().min(le) - ls;
        let column = utf16_len(&line[..col_b]);
        let length = utf16_len(&text[m.start()..m.end()]);
        // Aperçu centré sur la correspondance, 200 caractères au plus.
        let chars: Vec<(usize, char)> = line.char_indices().collect();
        let start_ci = chars
            .iter()
            .position(|(b, _)| *b >= col_b)
            .unwrap_or(chars.len());
        let end_ci = chars
            .iter()
            .position(|(b, _)| *b >= end_b)
            .unwrap_or(chars.len());
        let (from, to) = if chars.len() <= PREVIEW_MAX {
            (0, chars.len())
        } else {
            let mlen = end_ci - start_ci;
            let ctx = PREVIEW_MAX.saturating_sub(mlen) / 2;
            let from = start_ci.saturating_sub(ctx);
            let to = (from + PREVIEW_MAX).min(chars.len());
            (to.saturating_sub(PREVIEW_MAX), to)
        };
        let preview: String = chars[from..to].iter().map(|(_, c)| *c).collect();
        let prev_prefix: String = chars[from..start_ci.max(from)]
            .iter()
            .map(|(_, c)| *c)
            .collect();
        out.push(SearchMatch {
            line: (li + 1) as u32,
            column,
            length,
            preview,
            preview_column: utf16_len(&prev_prefix),
        });
    }
    out
}

/// Fichiers candidats du projet (hors exclusions et `.gitignore`).
pub fn candidate_files(
    root: &Path,
    exclude: &Option<GlobSet>,
    include: &Option<GlobSet>,
    user_exclude: &Option<GlobSet>,
) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let walker = ignore::WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(true)
        .parents(false)
        .build();
    for e in walker.flatten() {
        if !e.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let Some(rel) = crate::files::paths::to_rel(root, e.path()) else {
            continue;
        };
        if rel.starts_with(".git/") {
            continue;
        }
        if exclude.as_ref().is_some_and(|g| g.is_match(&rel))
            || user_exclude.as_ref().is_some_and(|g| g.is_match(&rel))
        {
            continue;
        }
        if include.as_ref().is_some_and(|g| !g.is_match(&rel)) {
            continue;
        }
        out.push((rel, e.path().to_path_buf()));
    }
    out.sort();
    out
}

/// Résultat d'une recherche complète (pour les tests et l'émission).
pub struct SearchOutcome {
    pub total_matches: u32,
    pub total_files: u32,
    pub truncated: bool,
}

/// Exécute la recherche ; `on_file` reçoit les résultats d'un fichier.
pub fn run_search(
    root: &Path,
    req: &SearchReq,
    files_exclude: &[String],
    overlay: &HashMap<String, String>,
    cancel: &CancellationToken,
    mut on_file: impl FnMut(&str, Vec<SearchMatch>),
) -> Result<SearchOutcome, IpcError> {
    let re = build_regex(req)?;
    let max = req.max_results.clamp(1, MAX_RESULTS) as usize;
    let excl = globset(files_exclude)?;
    let include = globset(&req.include_globs)?;
    let user_excl = globset(&req.exclude_globs)?;
    let files: Vec<(String, Option<PathBuf>)> = match req.scope {
        SearchScope::OpenFiles => req
            .open_rels
            .iter()
            .map(|r| (r.clone(), crate::files::paths::resolve_in(root, r).ok()))
            .collect(),
        SearchScope::Project => candidate_files(root, &excl, &include, &user_excl)
            .into_iter()
            .map(|(r, p)| (r, Some(p)))
            .collect(),
    };
    let mut total = 0usize;
    let mut nfiles = 0u32;
    let mut truncated = false;
    for (rel, path) in files {
        if cancel.is_cancelled() {
            break;
        }
        let text: String = match overlay.get(&rel) {
            Some(t) => t.clone(),
            None => {
                let Some(p) = path else { continue };
                let Ok(meta) = std::fs::metadata(&p) else {
                    continue;
                };
                if meta.len() > crate::files::MAX_READ {
                    continue;
                }
                let Ok(bytes) = std::fs::read(&p) else {
                    continue;
                };
                match crate::files::textfile::decode(&bytes, None) {
                    Ok(d) => d.text,
                    Err(_) => continue,
                }
            }
        };
        let m = find_matches(&text, &re, max - total);
        if !m.is_empty() {
            total += m.len();
            nfiles += 1;
            on_file(&rel, m);
        }
        if total >= max {
            truncated = true;
            break;
        }
    }
    Ok(SearchOutcome {
        total_matches: total as u32,
        total_files: nfiles,
        truncated,
    })
}

/// Remplacement sur le disque dans `rels` (fichiers non ouverts), écriture atomique.
pub fn replace(
    root: &Path,
    req: &ReplaceReq,
    selfw: &SelfWrites,
) -> Result<ReplaceResult, IpcError> {
    let re = build_regex(&req.search)?;
    let mut res = ReplaceResult {
        files_changed: 0,
        replacements: 0,
        failed: vec![],
    };
    // Sans regex, la chaîne de remplacement est littérale.
    let replacement: String = if req.search.is_regex {
        req.replacement.clone()
    } else {
        req.replacement.replace('$', "$$")
    };
    for rel in &req.rels {
        let r = (|| -> Result<u32, IpcError> {
            let fc = crate::files::read_file(root, rel, None)?;
            let n = re
                .find_iter(&fc.text)
                .filter(|m| !m.as_str().is_empty())
                .count() as u32;
            if n == 0 {
                return Ok(0);
            }
            let new_text = re.replace_all(&fc.text, replacement.as_str()).into_owned();
            let w = WriteFileReq {
                rel: rel.clone(),
                text: new_text,
                encoding: fc.encoding,
                eol: fc.eol,
                expected_hash: Some(fc.hash),
                force: false,
                create: false,
            };
            crate::files::write_file(root, &w, selfw)?;
            Ok(n)
        })();
        match r {
            Ok(0) => {}
            Ok(n) => {
                res.files_changed += 1;
                res.replacements += n;
            }
            Err(e) => res.failed.push(ReplaceFailure {
                rel: rel.clone(),
                error: e,
            }),
        }
    }
    Ok(res)
}

/// Regroupement des résultats par lots de 50 ms.
pub struct Batcher<F: FnMut(Vec<(String, Vec<SearchMatch>)>)> {
    pending: Vec<(String, Vec<SearchMatch>)>,
    last: Instant,
    emit: F,
}

impl<F: FnMut(Vec<(String, Vec<SearchMatch>)>)> Batcher<F> {
    pub fn new(emit: F) -> Self {
        Self {
            pending: vec![],
            last: Instant::now(),
            emit,
        }
    }
    pub fn push(&mut self, rel: &str, m: Vec<SearchMatch>) {
        self.pending.push((rel.to_string(), m));
        // Premier fichier immédiatement (premiers résultats en moins de 150 ms), puis lots de 50 ms.
        if self.last.elapsed() >= Duration::from_millis(50)
            || self.pending.len() == 1 && self.last.elapsed() < Duration::from_millis(1)
        {
            self.flush();
        }
    }
    pub fn flush(&mut self) {
        if !self.pending.is_empty() {
            (self.emit)(std::mem::take(&mut self.pending));
        }
        self.last = Instant::now();
    }
}

pub type Overlay = Arc<parking_lot::RwLock<HashMap<String, String>>>;

#[cfg(test)]
mod tests {
    use super::*;

    fn req(q: &str, regex: bool, case: bool, word: bool) -> SearchReq {
        SearchReq {
            query: q.into(),
            is_regex: regex,
            case_sensitive: case,
            whole_word: word,
            scope: SearchScope::Project,
            open_rels: vec![],
            include_globs: vec![],
            exclude_globs: vec![],
            max_results: 1000,
        }
    }

    #[test]
    fn utf16_columns_and_preview() {
        let re = build_regex(&req("moteur", false, false, false)).unwrap();
        let m = find_matches("intro\n𝔸é Le Moteur tourne\n", &re, 10);
        assert_eq!(m.len(), 1);
        // « 𝔸 » compte 2 unités UTF-16.
        assert_eq!((m[0].line, m[0].column, m[0].length), (2, 7, 6));
        assert_eq!(m[0].preview, "𝔸é Le Moteur tourne");
        assert_eq!(m[0].preview_column, 7);
        let long = format!("{}cible{}", "a".repeat(500), "b".repeat(500));
        let re = build_regex(&req("cible", false, true, false)).unwrap();
        let m = find_matches(&long, &re, 10);
        assert_eq!(m[0].preview.chars().count(), 200);
        let pc = m[0].preview_column as usize;
        assert_eq!(&m[0].preview[pc..pc + 5], "cible");
        assert!(pc > 80 && pc < 110);
    }

    #[test]
    fn options() {
        let t = "Section section sections\n";
        assert_eq!(
            find_matches(
                t,
                &build_regex(&req("section", false, false, false)).unwrap(),
                99
            )
            .len(),
            3
        );
        assert_eq!(
            find_matches(
                t,
                &build_regex(&req("section", false, true, false)).unwrap(),
                99
            )
            .len(),
            2
        );
        assert_eq!(
            find_matches(
                t,
                &build_regex(&req("section", false, false, true)).unwrap(),
                99
            )
            .len(),
            2
        );
        assert_eq!(
            find_matches(
                "\\ref{a} \\ref{bb}",
                &build_regex(&req(r"\\ref\{(\w+)\}", true, true, false)).unwrap(),
                99
            )
            .len(),
            2
        );
        assert_eq!(
            build_regex(&req("(", true, true, false)).unwrap_err().code,
            ErrorCode::InvalidArgument
        );
        // Sans regex, les métacaractères sont littéraux.
        assert_eq!(
            find_matches(
                "a.b axb",
                &build_regex(&req("a.b", false, true, false)).unwrap(),
                99
            )
            .len(),
            1
        );
    }

    #[test]
    fn project_search_with_overlay_and_excludes() {
        let d = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(d.path()).unwrap();
        std::fs::create_dir_all(root.join(".build")).unwrap();
        std::fs::write(root.join("a.tex"), "moteur disque\n").unwrap();
        std::fs::write(root.join("b.tex"), "rien\n").unwrap();
        std::fs::write(root.join(".build/main.log"), "moteur\n").unwrap();
        std::fs::write(root.join("img.png"), b"\x89PNG\x00\x00moteur").unwrap();
        let mut overlay = HashMap::new();
        overlay.insert("b.tex".to_string(), "moteur tampon\nmoteur\n".to_string());
        let mut got = vec![];
        let o = run_search(
            &root,
            &req("moteur", false, false, false),
            &[".build/**".into()],
            &overlay,
            &CancellationToken::new(),
            |r, m| got.push((r.to_string(), m.len())),
        )
        .unwrap();
        assert_eq!(
            got,
            vec![("a.tex".to_string(), 1), ("b.tex".to_string(), 2)]
        );
        assert_eq!((o.total_matches, o.total_files, o.truncated), (3, 2, false));
        let mut r = req("moteur", false, false, false);
        r.max_results = 2;
        let o = run_search(
            &root,
            &r,
            &[".build/**".into()],
            &overlay,
            &CancellationToken::new(),
            |_, _| {},
        )
        .unwrap();
        assert!(o.truncated);
        assert_eq!(o.total_matches, 2);
    }

    #[test]
    fn replace_on_disk_keeps_encoding() {
        let d = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(d.path()).unwrap();
        std::fs::write(
            root.join("a.tex"),
            b"\xEF\xBB\xBF\\ref{fig:a} et \\ref{fig:b}\r\n",
        )
        .unwrap();
        let sw = SelfWrites::new();
        let rr = ReplaceReq {
            search: req(r"\\ref\{fig:(\w)\}", true, true, false),
            replacement: r"\cref{fig:${1}}".into(),
            rels: vec!["a.tex".into(), "absent.tex".into()],
        };
        let r = replace(&root, &rr, &sw).unwrap();
        assert_eq!((r.files_changed, r.replacements, r.failed.len()), (1, 2, 1));
        assert_eq!(
            std::fs::read(root.join("a.tex")).unwrap(),
            b"\xEF\xBB\xBF\\cref{fig:a} et \\cref{fig:b}\r\n"
        );
        let rr = ReplaceReq {
            search: req("cref", false, true, false),
            replacement: "$x".into(),
            rels: vec!["a.tex".into()],
        };
        replace(&root, &rr, &sw).unwrap();
        assert!(
            std::fs::read_to_string(root.join("a.tex"))
                .unwrap()
                .contains("\\$x{fig:a}")
        );
    }
}
