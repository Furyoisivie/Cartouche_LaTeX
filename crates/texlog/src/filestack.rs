// SPDX-License-Identifier: GPL-3.0-or-later
//! Suivi de la pile des fichiers ouverts par TeX : `(./a.tex ... )` (LOG-02).
//!
//! Chaque `(` empile soit un chemin (s'il ressemble à un fichier), soit un
//! marqueur anonyme ; chaque `)` dépile. Les parenthèses du texte des messages
//! restent ainsi équilibrées sans fausser l'attribution des fichiers.

/// Extensions reconnues pour l'extension d'un chemin contenant des espaces.
const KNOWN_EXT: &[&str] = &[
    "tex", "sty", "cls", "clo", "cfg", "def", "fd", "aux", "toc", "lof", "lot", "out", "bbl",
    "ldf", "ltx", "dtx", "ins", "bib", "bst", "nav", "snm", "vrb", "ind", "idx", "gls", "acn",
    "lua", "map", "enc", "pfb", "tfm", "png", "jpg", "jpeg", "pdf", "eps", "mkii", "mkiv", "code",
    "dict", "bcf", "lbx", "bbx", "cbx", "tikz", "pgf", "csv", "dat", "txt",
];

#[derive(Debug, Default, Clone)]
pub struct FileStack {
    frames: Vec<Option<String>>,
}

/// Normalise un chemin de journal : guillemets retirés, `\` vers `/`, `./` initiaux retirés.
pub fn normalize_log_path(p: &str) -> String {
    let p = p.trim().trim_matches('"');
    let mut s = p.replace('\\', "/");
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.to_string();
    }
    // Doubles barres internes (MiKTeX produit parfois `tex//latex`).
    while s.contains("//") && !s.starts_with("//") {
        s = s.replace("//", "/");
    }
    s
}

fn is_delim(b: u8) -> bool {
    matches!(
        b,
        b' ' | b'\t' | b'(' | b')' | b'[' | b']' | b'{' | b'}' | b'<' | b'>' | b'"'
    )
}

fn has_ext(token: &str) -> bool {
    let base = token.rsplit(['/', '\\']).next().unwrap_or(token);
    match base.rfind('.') {
        Some(i) if i + 1 < base.len() && i > 0 => {
            let ext = &base[i + 1..];
            let mut chars = ext.chars();
            let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
            first_ok
                && ext.len() <= 10
                && ext
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        }
        _ => false,
    }
}

fn looks_like_path_start(token: &str) -> bool {
    let b = token.as_bytes();
    token.starts_with("./")
        || token.starts_with("../")
        || token.starts_with(".\\")
        || token.starts_with('/')
        || token.starts_with("~/")
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && (b[2] == b'/' || b[2] == b'\\'))
}

/// Vrai si `token` ressemble à un chemin de fichier.
pub fn looks_like_path(token: &str) -> bool {
    if token.is_empty() || token.len() > 4096 {
        return false;
    }
    if token.contains([',', ';', '=', '`', '\'', '*', '!', '?']) {
        return false;
    }
    looks_like_path_start(token) || has_ext(token)
}

/// Essaie de lire un chemin qui commence en `line[start..]`. Renvoie (chemin, fin en octets).
fn read_path(line: &str, start: usize) -> Option<(String, usize)> {
    let bytes = line.as_bytes();
    if start >= bytes.len() {
        return None;
    }
    if bytes[start] == b'"' {
        let rest = &line[start + 1..];
        let end = rest.find('"')?;
        let p = &rest[..end];
        if p.is_empty() {
            return None;
        }
        return Some((normalize_log_path(p), start + 1 + end + 1));
    }
    let mut end = start;
    while end < bytes.len() && !is_delim(bytes[end]) {
        end += 1;
    }
    let token = &line[start..end];
    if token.is_empty() {
        return None;
    }
    if looks_like_path(token) && has_ext(token) {
        return Some((normalize_log_path(token), end));
    }
    if looks_like_path_start(token)
        || (end < bytes.len() && bytes[end] == b' ' && !token.contains('.'))
    {
        // Chemin avec espaces non entre guillemets : étendre jusqu'à une extension connue
        // suivie d'un délimiteur, sans traverser de parenthèse.
        if let Some(ext_end) = extend_to_known_ext(line, start) {
            let p = &line[start..ext_end];
            if looks_like_path_start(p) || p.contains('/') || p.contains('\\') || has_ext(p) {
                return Some((normalize_log_path(p), ext_end));
            }
        }
        if looks_like_path_start(token) {
            return Some((normalize_log_path(token), end));
        }
    }
    None
}

fn extend_to_known_ext(line: &str, start: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut i = start;
    let limit = (start + 1024).min(bytes.len());
    while i < limit {
        let b = bytes[i];
        if b == b'(' || b == b')' || b == b'[' || b == b'{' || b == b'<' {
            return None;
        }
        if b == b'.' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_alphanumeric() {
                j += 1;
            }
            let ext = &line[i + 1..j];
            let delim_ok = j >= bytes.len() || is_delim(bytes[j]);
            if delim_ok && KNOWN_EXT.iter().any(|k| k.eq_ignore_ascii_case(ext)) {
                return Some(j);
            }
        }
        i += 1;
    }
    None
}

impl FileStack {
    pub fn new() -> Self {
        Self::default()
    }

    /// Fichier courant : le chemin le plus haut de la pile.
    pub fn current(&self) -> Option<&str> {
        self.frames.iter().rev().find_map(|f| f.as_deref())
    }

    pub fn depth(&self) -> usize {
        self.frames.len()
    }

    /// Applique les ouvertures et fermetures d'une ligne de journal.
    pub fn feed_line(&mut self, line: &str) {
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            match memchr::memchr2(b'(', b')', &bytes[i..]) {
                None => break,
                Some(off) => {
                    let pos = i + off;
                    if bytes[pos] == b'(' {
                        match read_path(line, pos + 1) {
                            Some((p, end)) => {
                                self.frames.push(Some(p));
                                i = end;
                            }
                            None => {
                                self.frames.push(None);
                                i = pos + 1;
                            }
                        }
                    } else {
                        self.frames.pop();
                        i = pos + 1;
                    }
                }
            }
        }
        // Garde-fou contre une croissance pathologique.
        if self.frames.len() > 4096 {
            self.frames.drain(..2048);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_nesting() {
        let mut s = FileStack::new();
        s.feed_line("(./main.tex LaTeX2e <2025-06-01>");
        assert_eq!(s.current(), Some("main.tex"));
        s.feed_line("(/usr/local/texlive/2026/texmf-dist/tex/latex/base/article.cls");
        assert!(s.current().unwrap().ends_with("article.cls"));
        s.feed_line("Document Class: article 2024/06/29 v1.4n Standard LaTeX document class");
        s.feed_line("(/usr/local/texlive/2026/texmf-dist/tex/latex/base/size10.clo))");
        assert_eq!(s.current(), Some("main.tex"));
        s.feed_line("(./chap1.tex (see the manual) [1]");
        assert_eq!(s.current(), Some("chap1.tex"));
        s.feed_line(")");
        assert_eq!(s.current(), Some("main.tex"));
    }

    #[test]
    fn quoted_and_spaces() {
        let mut s = FileStack::new();
        s.feed_line("(\"./chapitre 1.tex\"");
        assert_eq!(s.current(), Some("chapitre 1.tex"));
        s.feed_line(") (./Mémoire 2026/annexe A.tex");
        assert_eq!(s.current(), Some("Mémoire 2026/annexe A.tex"));
    }

    #[test]
    fn windows_paths() {
        let mut s = FileStack::new();
        s.feed_line(
            "(C:\\Users\\iker\\AppData\\Local\\Programs\\MiKTeX\\tex/latex/base\\article.cls",
        );
        assert_eq!(
            s.current(),
            Some("C:/Users/iker/AppData/Local/Programs/MiKTeX/tex/latex/base/article.cls")
        );
    }

    #[test]
    fn non_paths_are_markers() {
        let mut s = FileStack::new();
        s.feed_line("(./main.tex");
        s.feed_line("Overfull \\hbox (12.0pt too wide) (e.g., this) (v1.4) (Unicode):");
        assert_eq!(s.current(), Some("main.tex"));
        assert_eq!(s.depth(), 1);
    }
}
