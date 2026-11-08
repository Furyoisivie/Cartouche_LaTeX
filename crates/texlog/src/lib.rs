// SPDX-License-Identifier: GPL-3.0-or-later
//! Parseur de journaux LaTeX, latexmk, BibTeX, Biber, makeindex et Tectonic.
//!
//! Point d'entrée : [`parse_log`]. Le parseur n'échoue jamais : toute entrée
//! produit un [`ParsedLog`], éventuellement vide (LOG-06).

pub mod bib;
pub mod filestack;
pub mod model;
pub mod rules;
pub mod tokenizer;

pub use filestack::normalize_log_path;
pub use model::*;

/// Analyse un journal selon sa nature.
pub fn parse_log(text: &str, ctx: &LogContext) -> ParsedLog {
    let result = std::panic::catch_unwind(|| parse_inner(text, ctx));
    let mut parsed = result.unwrap_or_default();
    dedup(&mut parsed.entries);
    parsed
}

fn parse_inner(text: &str, ctx: &LogContext) -> ParsedLog {
    match ctx.kind {
        LogKind::Tex => rules::parse_tex(text, ctx),
        LogKind::LatexmkOutput => {
            // La sortie de latexmk contient aussi la sortie du moteur : seules les
            // lignes propres à latexmk sont retenues ici, le `.log` est lu à part.
            rules::parse_latexmk(text)
        }
        LogKind::BibtexBlg => bib::parse_bibtex(text),
        LogKind::BiberBlg => bib::parse_biber(text),
        LogKind::MakeindexIlg => bib::parse_makeindex(text),
        LogKind::TectonicOutput => rules::parse_tectonic(text),
    }
}

/// Analyse un fichier lu en octets (UTF-8 avec remplacement des octets invalides).
pub fn parse_log_bytes(bytes: &[u8], ctx: &LogContext) -> ParsedLog {
    parse_log(&String::from_utf8_lossy(bytes), ctx)
}

/// Supprime les doublons (même fichier, ligne, message, sévérité) en gardant le premier.
pub fn dedup(entries: &mut Vec<LogEntry>) {
    let mut seen = std::collections::HashSet::new();
    entries.retain(|e| seen.insert((e.severity, e.file.clone(), e.line, e.message.clone())));
}

/// Fusionne plusieurs journaux (log principal, `.blg`, sortie latexmk) :
/// dédoublonnés puis triés par fichier, ligne et ordre d'apparition (CMP-14).
pub fn merge(logs: Vec<ParsedLog>) -> ParsedLog {
    let mut out = ParsedLog::default();
    for l in logs {
        out.rerun_needed |= l.rerun_needed;
        out.bib_rerun_needed |= l.bib_rerun_needed;
        out.fatal |= l.fatal;
        if out.output_file.is_none() {
            out.output_file = l.output_file;
            out.pages = l.pages;
        }
        for m in l.missing_files {
            if !out.missing_files.contains(&m) {
                out.missing_files.push(m);
            }
        }
        out.entries.extend(l.entries);
    }
    dedup(&mut out.entries);
    out
}

/// Tri stable par fichier (les entrées sans fichier en dernier) puis ligne.
pub fn sort_entries(entries: &mut [LogEntry]) {
    entries.sort_by(|a, b| {
        let fa = a.file.as_deref();
        let fb = b.file.as_deref();
        match (fa, fb) {
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (Some(_), None) => std::cmp::Ordering::Less,
            _ => fa
                .cmp(&fb)
                .then(a.line.unwrap_or(u32::MAX).cmp(&b.line.unwrap_or(u32::MAX))),
        }
    });
}

/// Motifs MiKTeX d'installation de paquet à la volée (TEX-07, à vérifier sur MiKTeX 25).
/// Renvoie le nom du paquet si la ligne annonce une installation.
pub fn miktex_installing_package(line: &str) -> Option<String> {
    let t = line.trim();
    for prefix in [
        "Installing package ",
        "installing package ",
        "MiKTeX is installing package ",
    ] {
        if let Some(rest) = t.strip_prefix(prefix) {
            let name = rest
                .split(|c: char| c.is_whitespace() || c == '.' || c == '…')
                .next()
                .unwrap_or("");
            if !name.is_empty() {
                return Some(name.trim_matches(['\'', '"', '`']).to_string());
            }
        }
    }
    if let Some(idx) = t.find("mpm: installing package ") {
        let rest = &t[idx + "mpm: installing package ".len()..];
        let name = rest.split_whitespace().next().unwrap_or("");
        if !name.is_empty() {
            return Some(name.trim_matches(['\'', '"', '`', '.']).to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn miktex_patterns() {
        assert_eq!(
            miktex_installing_package("Installing package siunitx..."),
            Some("siunitx".into())
        );
        assert_eq!(
            miktex_installing_package("[mpm] mpm: installing package tcolorbox"),
            Some("tcolorbox".into())
        );
        assert_eq!(miktex_installing_package("Nothing here"), None);
    }

    #[test]
    fn empty_input() {
        let p = parse_log("", &LogContext::tex());
        assert!(p.entries.is_empty());
    }
}
