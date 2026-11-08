// SPDX-License-Identifier: GPL-3.0-or-later
//! Découpage en lignes logiques : fins de ligne CRLF/LF, recollage des lignes
//! coupées par TeX à `max_print_line` caractères (LOG-03).

/// Ligne logique : texte recollé et numéro (1-based) de la première ligne physique.
#[derive(Debug, Clone)]
pub struct Line<'a> {
    pub text: std::borrow::Cow<'a, str>,
    pub log_line: u32,
}

/// Largeur de coupure par défaut de TeX (`max_print_line = 79`).
pub const DEFAULT_WRAP: usize = 79;

/// Vrai si `line` a exactement la largeur de coupure (en octets pour pdfTeX,
/// en caractères pour XeTeX et LuaTeX).
fn is_wrapped(line: &str, widths: &[usize]) -> bool {
    let bytes = line.len();
    if bytes < DEFAULT_WRAP.min(*widths.iter().min().unwrap_or(&DEFAULT_WRAP)) {
        return false;
    }
    let chars = line.chars().count();
    widths.iter().any(|&w| bytes == w || chars == w)
}

/// Motifs qui ouvrent une nouvelle ligne de journal : une ligne qui commence
/// ainsi n'est jamais la suite d'une ligne coupée.
pub fn starts_new_record(line: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "! ",
        "!  ",
        "LaTeX ",
        "Package ",
        "Class ",
        "Overfull \\",
        "Underfull \\",
        "Latexmk:",
        "Output written on",
        "No pages of output",
        "Transcript written on",
        "Runaway argument",
        "Here is how much",
        "This is ",
        "**",
        "*geometry*",
        "Document Class:",
        "File: ",
        "Style option",
        "Dictionary:",
        "\\openout",
        "\\",
    ];
    if line.is_empty() {
        return true;
    }
    if PREFIXES.iter().any(|p| line.starts_with(p)) {
        return true;
    }
    // Ligne de continuation `(paquet)   suite` des messages de paquet.
    if let Some(rest) = line.strip_prefix('(')
        && let Some(close) = rest.find(')')
        && close > 0
        && !rest[..close].contains(' ')
        && rest[close + 1..].starts_with("  ")
    {
        return true;
    }
    if let Some(rest) = line.strip_prefix("l.") {
        return rest.bytes().next().is_some_and(|b| b.is_ascii_digit());
    }
    false
}

/// Découpe le texte en lignes physiques (sans `\r`).
pub fn physical_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l))
}

/// Produit les lignes logiques, en recollant les lignes coupées.
pub fn logical_lines(text: &str, max_print_line: Option<usize>) -> Vec<Line<'_>> {
    let mut widths = vec![DEFAULT_WRAP];
    if let Some(w) = max_print_line
        && w != DEFAULT_WRAP
        && w > 10
    {
        widths.push(w);
    }
    let phys: Vec<&str> = physical_lines(text).collect();
    // Le dernier élément est vide si le texte finit par un saut de ligne.
    let n = if phys.last().is_some_and(|l| l.is_empty()) {
        phys.len() - 1
    } else {
        phys.len()
    };
    let mut out = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        let start = i;
        let first = phys[i];
        if i + 1 < n && is_wrapped(first, &widths) && !starts_new_record(phys[i + 1]) {
            let mut s = String::with_capacity(first.len() * 2);
            s.push_str(first);
            i += 1;
            loop {
                let cur = phys[i];
                s.push_str(cur);
                if i + 1 < n && is_wrapped(cur, &widths) && !starts_new_record(phys[i + 1]) {
                    i += 1;
                } else {
                    break;
                }
            }
            out.push(Line {
                text: std::borrow::Cow::Owned(s),
                log_line: (start + 1) as u32,
            });
        } else {
            out.push(Line {
                text: std::borrow::Cow::Borrowed(first),
                log_line: (start + 1) as u32,
            });
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crlf_is_stripped() {
        let l = logical_lines("a\r\nb\r\n", None);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].text, "a");
        assert_eq!(l[1].log_line, 2);
    }

    #[test]
    fn wrapped_lines_are_joined() {
        let a = "x".repeat(79);
        let text = format!("{a}\nyz\nnext\n");
        let l = logical_lines(&text, None);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].text, format!("{a}yz"));
        assert_eq!(l[1].log_line, 3);
    }

    #[test]
    fn wrap_not_joined_before_record() {
        let a = "x".repeat(79);
        let text = format!("{a}\n! Undefined control sequence.\n");
        let l = logical_lines(&text, None);
        assert_eq!(l.len(), 2);
    }

    #[test]
    fn pdftex_counts_bytes() {
        // 77 caractères dont 2 accents (2 octets chacun) = 79 octets.
        let a = format!("{}éé", "x".repeat(75));
        assert_eq!(a.len(), 79);
        let text = format!("{a}\nsuite\n");
        let l = logical_lines(&text, None);
        assert_eq!(l.len(), 1);
    }
}
