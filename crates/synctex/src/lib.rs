// SPDX-License-Identifier: GPL-3.0-or-later
//! Lecture des fichiers SyncTeX (`.synctex.gz` ou `.synctex`) en un index
//! mémoire, et requêtes avant/inverse en points PDF (origine en haut à gauche).
//!
//! Exemple :
//! ```
//! let idx = synctex::parse_bytes(b"SyncTeX Version:1\nInput:1:./a.tex\nMagnification:1000\nUnit:1\nX Offset:0\nY Offset:0\nContent:\n{1\n[1,1:0,0:100,100,0\n(1,3:0,50:100,10,2\n)\n]\n}1\nPostamble:\n", &Default::default()).unwrap();
//! assert_eq!(idx.forward("a.tex", 3, false).rects.len(), 1);
//! ```

pub mod index;
pub mod model;
pub mod query;
pub mod reader;

pub use index::SynctexIndex;
pub use model::*;
pub use query::ForwardResult;
pub use reader::{ReadError, ReadOptions, parse_bytes, parse_text};

/// Normalise un chemin `Input:` : séparateurs `/`, segments `.` supprimés,
/// `..` résolus, rendu absolu par rapport à `base_dir` s'il est relatif ;
/// minuscules si `case_insensitive`.
pub fn normalize_path(base_dir: Option<&str>, path: &str, case_insensitive: bool) -> String {
    let p = path.trim().trim_matches('"').replace('\\', "/");
    let is_abs = p.starts_with('/') || (p.len() >= 2 && p.as_bytes()[1] == b':');
    let full = match (is_abs, base_dir) {
        (false, Some(b)) if !b.is_empty() => {
            format!("{}/{}", b.replace('\\', "/").trim_end_matches('/'), p)
        }
        _ => p,
    };
    let lead = if full.starts_with("//") {
        "//"
    } else if full.starts_with('/') {
        "/"
    } else {
        ""
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in full.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if parts
                    .last()
                    .is_some_and(|l| *l != ".." && !l.ends_with(':'))
                {
                    parts.pop();
                } else if lead.is_empty() && parts.is_empty() {
                    parts.push("..");
                }
            }
            s => parts.push(s),
        }
    }
    let out = format!("{lead}{}", parts.join("/"));
    if case_insensitive {
        out.to_lowercase()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize() {
        assert_eq!(
            normalize_path(Some("/p/proj"), "./chap/../a.tex", false),
            "/p/proj/a.tex"
        );
        assert_eq!(
            normalize_path(
                Some("C:\\Users\\X\\Mémoire"),
                ".\\chapitres\\chapitre 1.tex",
                true
            ),
            "c:/users/x/mémoire/chapitres/chapitre 1.tex"
        );
        assert_eq!(
            normalize_path(None, "C:/a//b/./c.tex", false),
            "C:/a/b/c.tex"
        );
        assert_eq!(normalize_path(None, "./a.tex", false), "a.tex");
    }
}
