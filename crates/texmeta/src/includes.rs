// SPDX-License-Identifier: GPL-3.0-or-later
//! Inclusions `\input`, `\include`, `\subfile`, `\import`, `\subimport`,
//! `\includeonly`, bibliographies ; résolution des chemins et graphe (PRJ-04).

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::SourceSet;
use crate::scan::{read_group, read_optional};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IncludeKind {
    Input,
    Include,
    Subfile,
    Import,
    Subimport,
    /// `\bibliography{a,b}` ou `\addbibresource{a.bib}`.
    Bibliography,
}

/// Inclusion telle qu'écrite dans le source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawInclude {
    pub kind: IncludeKind,
    /// Premier argument de `\import`/`\subimport` (dossier).
    pub dir: Option<String>,
    pub arg: String,
    pub line: u32,
    /// Position en octets dans le texte (pour l'ordre avec le plan).
    pub offset: usize,
}

/// Texte sans commentaires, mêmes positions de lignes.
pub struct CodeText {
    pub code: String,
    pub line_starts: Vec<usize>,
    /// Commentaires (ligne, texte après `%`).
    pub comments: Vec<(u32, String)>,
}

impl CodeText {
    pub fn new(text: &str) -> Self {
        let mut code = String::with_capacity(text.len());
        let mut line_starts = Vec::new();
        let mut comments = Vec::new();
        for (i, raw) in text.split('\n').enumerate() {
            let raw = raw.strip_suffix('\r').unwrap_or(raw);
            line_starts.push(code.len());
            let c = crate::scan::strip_comment(raw);
            code.push_str(c);
            if c.len() < raw.len() {
                comments.push(((i + 1) as u32, raw[c.len() + 1..].to_string()));
            }
            code.push('\n');
        }
        Self {
            code,
            line_starts,
            comments,
        }
    }

    /// Ligne (1-based) d'une position en octets.
    pub fn line_of(&self, offset: usize) -> u32 {
        match self.line_starts.binary_search(&offset) {
            Ok(i) => (i + 1) as u32,
            Err(i) => i as u32,
        }
    }
}

/// Lit un nom de commande à `pos` (juste après `\`). Renvoie (nom, fin).
pub fn command_at(code: &str, pos: usize) -> (&str, usize) {
    let b = code.as_bytes();
    let mut end = pos;
    while end < b.len() && (b[end].is_ascii_alphabetic() || b[end] == b'@') {
        end += 1;
    }
    (&code[pos..end], end)
}

fn read_space_arg(code: &str, pos: usize) -> Option<(&str, usize)> {
    let b = code.as_bytes();
    let mut p = pos;
    if p >= b.len() || !(b[p] == b' ' || b[p] == b'\t') {
        return None;
    }
    while p < b.len() && (b[p] == b' ' || b[p] == b'\t') {
        p += 1;
    }
    let start = p;
    while p < b.len()
        && !matches!(
            b[p],
            b' ' | b'\t' | b'\n' | b'\r' | b'\\' | b'{' | b'}' | b'%'
        )
    {
        p += 1;
    }
    if p > start {
        Some((&code[start..p], p))
    } else {
        None
    }
}

/// Extrait les inclusions d'un texte (commentaires ignorés).
pub fn scan_includes(text: &str) -> Vec<RawInclude> {
    scan_includes_code(&CodeText::new(text))
}

pub fn scan_includes_code(ct: &CodeText) -> Vec<RawInclude> {
    let code = ct.code.as_str();
    let mut out = Vec::new();
    for pos in memchr_iter(code) {
        let (name, end) = command_at(code, pos + 1);
        let kind = match name {
            "input" => IncludeKind::Input,
            "include" => IncludeKind::Include,
            "subfile" => IncludeKind::Subfile,
            "import" | "inputfrom" | "includefrom" => IncludeKind::Import,
            "subimport" | "subinputfrom" | "subincludefrom" => IncludeKind::Subimport,
            "bibliography" | "addbibresource" | "addglobalbib" => IncludeKind::Bibliography,
            _ => continue,
        };
        let line = ct.line_of(pos);
        match kind {
            IncludeKind::Import | IncludeKind::Subimport => {
                let mut p = end;
                if code.as_bytes().get(p) == Some(&b'*') {
                    p += 1;
                }
                let Some((dir, p2)) = read_group(code, p) else {
                    continue;
                };
                let Some((file, _)) = read_group(code, p2) else {
                    continue;
                };
                out.push(RawInclude {
                    kind,
                    dir: Some(dir.trim().to_string()),
                    arg: file.trim().to_string(),
                    line,
                    offset: pos,
                });
            }
            IncludeKind::Bibliography => {
                let mut p = end;
                while let Some((_, p2)) = read_optional(code, p) {
                    p = p2;
                }
                let Some((arg, _)) = read_group(code, p) else {
                    continue;
                };
                for part in arg.split(',') {
                    let part = part.trim();
                    if !part.is_empty() {
                        out.push(RawInclude {
                            kind,
                            dir: None,
                            arg: part.to_string(),
                            line,
                            offset: pos,
                        });
                    }
                }
            }
            _ => {
                if let Some((arg, _)) = read_group(code, end) {
                    out.push(RawInclude {
                        kind,
                        dir: None,
                        arg: arg.trim().to_string(),
                        line,
                        offset: pos,
                    });
                } else if kind == IncludeKind::Input
                    && let Some((arg, _)) = read_space_arg(code, end)
                {
                    out.push(RawInclude {
                        kind,
                        dir: None,
                        arg: arg.to_string(),
                        line,
                        offset: pos,
                    });
                }
            }
        }
    }
    out
}

/// Positions des `\` dans le code.
pub fn memchr_iter(code: &str) -> impl Iterator<Item = usize> + '_ {
    code.bytes()
        .enumerate()
        .filter(|(_, b)| *b == b'\\')
        .map(|(i, _)| i)
}

/// `\includeonly{a,b}` : liste des fichiers autorisés (sans extension).
pub fn scan_includeonly(text: &str) -> Option<Vec<String>> {
    let ct = CodeText::new(text);
    let code = ct.code.as_str();
    for pos in memchr_iter(code) {
        let (name, end) = command_at(code, pos + 1);
        if name == "includeonly"
            && let Some((arg, _)) = read_group(code, end)
        {
            return Some(
                arg.split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect(),
            );
        }
    }
    None
}

/// Normalise un chemin relatif au projet : `/`, sans `.`, `..` résolus.
/// `None` s'il sort du projet ou s'il est absolu.
pub fn normalize_rel(path: &str) -> Option<String> {
    let p = path.replace('\\', "/");
    if p.starts_with('/') || (p.len() >= 2 && p.as_bytes()[1] == b':') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

/// Dossier d'un chemin relatif (`""` pour la racine du projet).
pub fn parent_dir(rel: &str) -> &str {
    match rel.rfind('/') {
        Some(i) => &rel[..i],
        None => "",
    }
}

pub fn join_rel(dir: &str, path: &str) -> Option<String> {
    if dir.is_empty() {
        normalize_rel(path)
    } else {
        normalize_rel(&format!("{dir}/{path}"))
    }
}

/// Candidats de nom de fichier pour une inclusion, dans l'ordre de TeX.
fn candidates(kind: IncludeKind, arg: &str) -> Vec<String> {
    let arg = arg.trim().trim_matches('"').to_string();
    match kind {
        IncludeKind::Include => vec![format!("{arg}.tex")],
        IncludeKind::Bibliography => {
            if arg.ends_with(".bib") {
                vec![arg]
            } else {
                vec![format!("{arg}.bib"), arg]
            }
        }
        _ => {
            // TeX essaie d'abord `<nom>.tex`, puis le nom tel quel (extension explicite).
            if arg.ends_with(".tex") {
                vec![arg]
            } else {
                vec![format!("{arg}.tex"), arg]
            }
        }
    }
}

/// Résout une inclusion en chemin relatif au projet.
///
/// - `base_dir` : dossier de référence des chemins (dossier de la racine, ou
///   dossier d'import courant pour les fichiers inclus par `\import`) ;
/// - `includer_dir` : dossier du fichier qui contient la commande (repli).
///
/// Renvoie (chemin, nouveau dossier de référence pour le fichier inclus).
pub fn resolve(
    inc: &RawInclude,
    base_dir: &str,
    includer_dir: &str,
    exists: &dyn Fn(&str) -> bool,
) -> Option<(String, String)> {
    let (search_dir, new_base) = match inc.kind {
        IncludeKind::Import => {
            let d = inc.dir.clone().unwrap_or_default();
            let d = normalize_rel(&d).unwrap_or_default();
            (d.clone(), d)
        }
        IncludeKind::Subimport => {
            let d = inc.dir.clone().unwrap_or_default();
            let d = join_rel(base_dir, &d).unwrap_or_else(|| base_dir.to_string());
            (d.clone(), d)
        }
        _ => (base_dir.to_string(), base_dir.to_string()),
    };
    let names = candidates(inc.kind, &inc.arg);
    for dir in [search_dir.as_str(), includer_dir] {
        for n in &names {
            if let Some(rel) = join_rel(dir, n)
                && exists(&rel)
            {
                let nb = if matches!(inc.kind, IncludeKind::Import | IncludeKind::Subimport) {
                    new_base.clone()
                } else {
                    base_dir.to_string()
                };
                return Some((rel, nb));
            }
        }
    }
    None
}

/// Arête du graphe d'inclusion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncludeEdge {
    pub kind: IncludeKind,
    pub raw: String,
    pub line: u32,
    pub target: Option<String>,
}

/// Graphe d'inclusion à partir d'une racine.
#[derive(Debug, Clone, Default)]
pub struct IncludeGraph {
    pub root: String,
    /// Fichiers `.tex` atteints, dans l'ordre d'inclusion (racine comprise, en premier).
    pub files: Vec<String>,
    /// Fichiers `.bib` déclarés.
    pub bib_files: Vec<String>,
    pub edges: HashMap<String, Vec<IncludeEdge>>,
    /// Fichiers référencés mais introuvables (argument brut).
    pub missing: Vec<String>,
    pub has_cycle: bool,
}

impl IncludeGraph {
    pub fn contains(&self, rel: &str) -> bool {
        self.files
            .iter()
            .any(|f| f == rel || f.eq_ignore_ascii_case(rel))
    }
}

/// Construit le graphe transitif à partir de `root`. Les cycles sont détectés
/// sans boucle infinie ; la profondeur est bornée à 64.
pub fn build_graph(root: &str, sources: &dyn SourceSet) -> IncludeGraph {
    let mut g = IncludeGraph {
        root: root.to_string(),
        ..Default::default()
    };
    let mut visited: HashSet<String> = HashSet::new();
    let root_dir = parent_dir(root).to_string();
    walk(
        root,
        &root_dir,
        sources,
        &mut g,
        &mut visited,
        &mut Vec::new(),
    );
    g
}

fn walk(
    rel: &str,
    base: &str,
    src: &dyn SourceSet,
    g: &mut IncludeGraph,
    visited: &mut HashSet<String>,
    stack: &mut Vec<String>,
) {
    let key = rel.to_ascii_lowercase();
    if stack.iter().any(|s| s == &key) {
        g.has_cycle = true;
        return;
    }
    if !visited.insert(key.clone()) || stack.len() > 64 {
        return;
    }
    g.files.push(rel.to_string());
    let Some(text) = src.text(rel) else { return };
    stack.push(key);
    let incs = scan_includes(&text);
    let includer_dir = parent_dir(rel).to_string();
    let exists = |p: &str| src.exists(p);
    let mut edges = Vec::new();
    for inc in incs {
        let resolved = resolve(&inc, base, &includer_dir, &exists);
        edges.push(IncludeEdge {
            kind: inc.kind,
            raw: inc.arg.clone(),
            line: inc.line,
            target: resolved.as_ref().map(|r| r.0.clone()),
        });
        match (inc.kind, resolved) {
            (IncludeKind::Bibliography, Some((p, _))) => {
                if !g.bib_files.contains(&p) {
                    g.bib_files.push(p);
                }
            }
            (IncludeKind::Bibliography, None) => g.missing.push(inc.arg.clone()),
            (_, Some((p, nb))) => walk(&p, &nb, src, g, visited, stack),
            (_, None) => g.missing.push(inc.arg.clone()),
        }
    }
    g.edges.insert(rel.to_string(), edges);
    stack.pop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_forms() {
        let t = "\\input{a}\n\\input b.tex\n% \\input{commented}\n\\include{chap/c}\n\\subfile{sub/s}\n\\import{dir/}{f}\n\\subimport*{x/}{y}\n\\bibliography{r1, r2}\n\\addbibresource[location=local]{biblio.bib}\n\\input{\"chapitre 1\"}\n";
        let incs = scan_includes(t);
        let v: Vec<(IncludeKind, Option<&str>, &str, u32)> = incs
            .iter()
            .map(|i| (i.kind, i.dir.as_deref(), i.arg.as_str(), i.line))
            .collect();
        assert_eq!(
            v,
            vec![
                (IncludeKind::Input, None, "a", 1),
                (IncludeKind::Input, None, "b.tex", 2),
                (IncludeKind::Include, None, "chap/c", 4),
                (IncludeKind::Subfile, None, "sub/s", 5),
                (IncludeKind::Import, Some("dir/"), "f", 6),
                (IncludeKind::Subimport, Some("x/"), "y", 7),
                (IncludeKind::Bibliography, None, "r1", 8),
                (IncludeKind::Bibliography, None, "r2", 8),
                (IncludeKind::Bibliography, None, "biblio.bib", 9),
                (IncludeKind::Input, None, "\"chapitre 1\"", 10),
            ]
        );
    }

    #[test]
    fn normalize() {
        assert_eq!(normalize_rel("./a/../b/c.tex").as_deref(), Some("b/c.tex"));
        assert_eq!(normalize_rel("../x.tex"), None);
        assert_eq!(normalize_rel("a\\b.tex").as_deref(), Some("a/b.tex"));
    }

    #[test]
    fn inputs_not_matching_longer_commands() {
        assert!(scan_includes("\\inputencoding{latin1}\\includegraphics{a.png}").is_empty());
    }
}
