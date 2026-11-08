// SPDX-License-Identifier: GPL-3.0-or-later
//! Commentaires magiques `% !TeX ...`, `% !BIB ...`, `%!LW recipe=...` (PRJ-03).

use serde::{Deserialize, Serialize};

/// Programme demandé (TS : `TexProgram`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TexProgram {
    Pdflatex,
    Xelatex,
    Lualatex,
    Latex,
    Tectonic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BibProgram {
    Biber,
    Bibtex,
}

/// TS : `MagicComments`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MagicComments {
    pub root: Option<String>,
    pub program: Option<TexProgram>,
    pub program_raw: Option<String>,
    pub spellcheck: Option<String>,
    pub encoding: Option<String>,
    pub bib_program: Option<BibProgram>,
    pub lw_recipe: Option<String>,
    /// Hors contrat : vrai si un commentaire demande `shell-escape` (confiance, PRJ-06).
    #[serde(skip)]
    pub wants_shell_escape: bool,
}

/// Nombre de lignes examinées en tête de fichier.
pub const MAGIC_LINES: usize = 20;

fn parse_program(raw: &str) -> Option<TexProgram> {
    let first = raw.split_whitespace().next()?.to_ascii_lowercase();
    let first = first.trim_end_matches(".exe");
    Some(match first {
        "pdflatex" | "pdftex" | "latexmk" | "pdflatexmk" => TexProgram::Pdflatex,
        "xelatex" | "xetex" | "xelatexmk" => TexProgram::Xelatex,
        "lualatex" | "luatex" | "lualatexmk" | "luahblatex" => TexProgram::Lualatex,
        "latex" => TexProgram::Latex,
        "tectonic" => TexProgram::Tectonic,
        _ => return None,
    })
}

/// Lit les commentaires magiques des 20 premières lignes de `text`.
pub fn parse_magic(text: &str) -> MagicComments {
    let mut m = MagicComments::default();
    for line in text.lines().take(MAGIC_LINES) {
        let t = line.trim_start_matches('\u{feff}').trim();
        let Some(body) = t.strip_prefix('%') else {
            continue;
        };
        let body = body.trim_start_matches('%').trim_start();
        // `%!LW recipe=...` (LaTeX Workshop)
        if let Some(rest) = strip_ci(body, "!LW") {
            let rest = rest.trim_start();
            if let Some(v) = strip_ci(rest, "recipe") {
                let v = v.trim_start().trim_start_matches('=').trim();
                if !v.is_empty() {
                    m.lw_recipe = Some(v.to_string());
                }
            }
            continue;
        }
        if let Some(rest) = strip_ci(body, "!BIB") {
            if let Some((key, value)) = key_value(rest) {
                let k = key.to_ascii_lowercase();
                if k == "program" || k == "ts-program" {
                    m.bib_program = match value.to_ascii_lowercase().trim_end_matches(".exe") {
                        "biber" => Some(BibProgram::Biber),
                        "bibtex" | "bibtex8" | "bibtexu" => Some(BibProgram::Bibtex),
                        _ => m.bib_program,
                    };
                }
            }
            continue;
        }
        let Some(rest) = strip_ci(body, "!TeX") else {
            continue;
        };
        let Some((key, value)) = key_value(rest) else {
            continue;
        };
        match key.to_ascii_lowercase().as_str() {
            "root" => m.root = Some(value.trim_matches('"').to_string()),
            "program" | "ts-program" => {
                m.program_raw = Some(value.to_string());
                m.program = parse_program(value);
                if value.contains("shell-escape") || value.contains("enable-write18") {
                    m.wants_shell_escape = true;
                }
            }
            "spellcheck" => m.spellcheck = Some(value.to_string()),
            "encoding" => m.encoding = Some(value.to_string()),
            "options" | "ts-options"
                if (value.contains("shell-escape") || value.contains("enable-write18")) =>
            {
                m.wants_shell_escape = true;
            }
            _ => {}
        }
    }
    m
}

fn strip_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len()
        && s.is_char_boundary(prefix.len())
        && s[..prefix.len()].eq_ignore_ascii_case(prefix)
    {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

fn key_value(rest: &str) -> Option<(&str, &str)> {
    // L'espace est requis entre `!TeX` et la clé.
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let (k, v) = rest.split_once('=')?;
    let k = k.trim();
    let v = v.trim();
    if k.is_empty() || v.is_empty() || k.contains(char::is_whitespace) {
        return None;
    }
    Some((k, v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants() {
        let m = parse_magic(
            "% !TeX root = ../rapport.tex\n%!TEX program=XeLaTeX\n% !TeX spellcheck = fr_FR\n",
        );
        assert_eq!(m.root.as_deref(), Some("../rapport.tex"));
        assert_eq!(m.program, Some(TexProgram::Xelatex));
        assert_eq!(m.program_raw.as_deref(), Some("XeLaTeX"));
        assert_eq!(m.spellcheck.as_deref(), Some("fr_FR"));
    }

    #[test]
    fn ts_program_bib_lw() {
        let m = parse_magic(
            "%!TeX TS-program = lualatex\n% !BIB program = biber\n%!LW recipe=latexmk (xelatex)\n% !TeX encoding = latin1\n",
        );
        assert_eq!(m.program, Some(TexProgram::Lualatex));
        assert_eq!(m.bib_program, Some(BibProgram::Biber));
        assert_eq!(m.lw_recipe.as_deref(), Some("latexmk (xelatex)"));
        assert_eq!(m.encoding.as_deref(), Some("latin1"));
    }

    #[test]
    fn only_comment_lines_and_first_20() {
        let mut s = String::from("\\newcommand{\\x}{% !TeX program = xelatex}\n");
        for _ in 0..25 {
            s.push_str("text\n");
        }
        s.push_str("% !TeX root = late.tex\n");
        let m = parse_magic(&s);
        assert_eq!(m.program, None);
        assert_eq!(m.root, None);
    }

    #[test]
    fn shell_escape() {
        assert!(parse_magic("% !TeX program = pdflatex --shell-escape\n").wants_shell_escape);
        assert!(parse_magic("% !TeX options = -shell-escape\n").wants_shell_escape);
        assert!(!parse_magic("% !TeX program = pdflatex\n").wants_shell_escape);
    }

    #[test]
    fn bom_first_line() {
        let m = parse_magic("\u{feff}% !TeX program = lualatex\n");
        assert_eq!(m.program, Some(TexProgram::Lualatex));
    }
}
