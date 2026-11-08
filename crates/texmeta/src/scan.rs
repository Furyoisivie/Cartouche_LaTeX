// SPDX-License-Identifier: GPL-3.0-or-later
//! Outils de balayage du source LaTeX : suppression des commentaires,
//! lecture d'arguments entre accolades ou crochets.

/// Renvoie la partie de `line` avant le premier `%` non échappé.
pub fn strip_comment(line: &str) -> &str {
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'%' => return &line[..i],
            _ => i += 1,
        }
    }
    line
}

/// Partie commentée d'une ligne (après le premier `%` non échappé), si elle existe.
pub fn comment_part(line: &str) -> Option<&str> {
    let code = strip_comment(line);
    if code.len() < line.len() {
        Some(&line[code.len() + 1..])
    } else {
        None
    }
}

/// Lit un groupe `{...}` équilibré qui commence à `s[pos]` (après espaces).
/// Renvoie (contenu, position après `}`).
pub fn read_group(s: &str, pos: usize) -> Option<(&str, usize)> {
    read_delimited(s, pos, b'{', b'}')
}

/// Lit un argument optionnel `[...]` qui commence à `s[pos]` (après espaces).
pub fn read_optional(s: &str, pos: usize) -> Option<(&str, usize)> {
    read_delimited(s, pos, b'[', b']')
}

fn read_delimited(s: &str, mut pos: usize, open: u8, close: u8) -> Option<(&str, usize)> {
    let b = s.as_bytes();
    while pos < b.len() && (b[pos] == b' ' || b[pos] == b'\t') {
        pos += 1;
    }
    if pos >= b.len() || b[pos] != open {
        return None;
    }
    let start = pos + 1;
    // Profondeur d'accolades à l'intérieur de l'argument.
    let mut depth = 0i32;
    let mut i = start;
    while i < b.len() {
        let c = b[i];
        if c == b'\\' {
            i += 2;
            continue;
        }
        if c == close && depth == 0 {
            return Some((&s[start..i], i + 1));
        }
        if c == b'{' {
            depth += 1;
        } else if c == b'}' {
            depth -= 1;
            if depth < 0 {
                return None;
            }
        }
        i += 1;
    }
    None
}

/// Saute les arguments optionnels et l'astérisque éventuelle après une commande.
pub fn skip_star_and_optionals(s: &str, mut pos: usize) -> (bool, usize) {
    let b = s.as_bytes();
    let mut starred = false;
    if pos < b.len() && b[pos] == b'*' {
        starred = true;
        pos += 1;
    }
    while let Some((_, p)) = read_optional(s, pos) {
        pos = p;
    }
    (starred, pos)
}

/// Retire les commandes de mise en forme simples d'un titre pour l'affichage.
pub fn clean_title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let mut name = String::new();
                while let Some(&n) = chars.peek() {
                    if n.is_ascii_alphabetic() {
                        name.push(n);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if name.is_empty() {
                    if let Some(n) = chars.next() {
                        match n {
                            '\\' => out.push(' '),
                            '&' | '%' | '$' | '#' | '_' | '{' | '}' => out.push(n),
                            _ => {}
                        }
                    }
                } else if name == "LaTeX" {
                    out.push_str("LaTeX");
                } else if name == "TeX" {
                    out.push_str("TeX");
                }
            }
            '{' | '}' | '~' => {
                if c == '~' {
                    out.push(' ');
                }
            }
            '$' => {}
            _ => out.push(c),
        }
    }
    let collapsed: Vec<&str> = out.split_whitespace().collect();
    collapsed.join(" ")
}

pub fn truncate_chars(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(n).collect();
        t.push('…');
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments() {
        assert_eq!(strip_comment(r"a \% b % c"), r"a \% b ");
        assert_eq!(strip_comment(r"a \\% c"), r"a \\");
        assert_eq!(
            comment_part("x % !TeX root = a.tex"),
            Some(" !TeX root = a.tex")
        );
    }

    #[test]
    fn groups() {
        assert_eq!(read_group("{a{b}c}d", 0), Some(("a{b}c", 7)));
        assert_eq!(read_group(" {x}", 0), Some(("x", 4)));
        assert_eq!(read_optional("[a]{b}", 0), Some(("a", 3)));
        assert_eq!(read_group("{a", 0), None);
    }

    #[test]
    fn titles() {
        assert_eq!(
            clean_title(r"Le \emph{dimensionnement} du \textbf{moteur}"),
            "Le dimensionnement du moteur"
        );
        assert_eq!(clean_title(r"R\&D et $x^2$"), "R&D et x^2");
    }
}
