// SPDX-License-Identifier: GPL-3.0-or-later
//! Plan du document (PRJ-05) : préambule, sectionnement, labels, figures,
//! tableaux, TODO et inclusions, multi-fichiers dans l'ordre d'inclusion.
//!
//! Niveaux (`OutlineNode.level`) : préambule 0, éléments du préambule 1,
//! partie 0, chapitre 1, section 2, sous-section 3, sous-sous-section 4,
//! paragraphe 5, annexe 0 (conteneur des chapitres suivants) ; éléments terminaux (label, figure, tableau,
//! TODO, inclusion) 6.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::SourceSet;
use crate::includes::{CodeText, IncludeKind, RawInclude, command_at, parent_dir, resolve};
use crate::scan::{
    clean_title, read_group, read_optional, skip_star_and_optionals, truncate_chars,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutlineKind {
    Preamble,
    Documentclass,
    Package,
    LocalSty,
    Part,
    Chapter,
    Section,
    Subsection,
    Subsubsection,
    Paragraph,
    Appendix,
    Label,
    Figure,
    Table,
    Todo,
    Include,
}

/// TS : `OutlineNode`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineNode {
    pub id: String,
    pub kind: OutlineKind,
    pub level: u32,
    pub title: String,
    pub rel: String,
    pub line: u32,
    pub starred: bool,
    pub children: Vec<OutlineNode>,
}

pub const LEAF_LEVEL: u32 = 6;
const CAPTION_MAX: usize = 60;

fn section_level(name: &str) -> Option<(OutlineKind, u32)> {
    Some(match name {
        "part" | "addpart" => (OutlineKind::Part, 0),
        "chapter" | "addchap" => (OutlineKind::Chapter, 1),
        "section" | "addsec" => (OutlineKind::Section, 2),
        "subsection" => (OutlineKind::Subsection, 3),
        "subsubsection" => (OutlineKind::Subsubsection, 4),
        "paragraph" => (OutlineKind::Paragraph, 5),
        _ => return None,
    })
}

struct Builder {
    arena: Vec<OutlineNode>,
    parent: Vec<Option<usize>>,
    kids: Vec<Vec<usize>>,
    roots: Vec<usize>,
    /// Pile des sections ouvertes (index dans l'arène).
    sections: Vec<usize>,
    /// Flottant ouvert (figure ou tableau) pour rattacher légende et label.
    float: Option<usize>,
    counter: usize,
}

impl Builder {
    fn new() -> Self {
        Self {
            arena: vec![],
            parent: vec![],
            kids: vec![],
            roots: vec![],
            sections: vec![],
            float: None,
            counter: 0,
        }
    }

    fn make(
        &mut self,
        kind: OutlineKind,
        level: u32,
        title: String,
        rel: &str,
        line: u32,
        starred: bool,
    ) -> usize {
        self.counter += 1;
        let id = format!("{rel}:{line}:{}", self.counter);
        self.arena.push(OutlineNode {
            id,
            kind,
            level,
            title,
            rel: rel.to_string(),
            line,
            starred,
            children: vec![],
        });
        self.parent.push(None);
        self.kids.push(vec![]);
        self.arena.len() - 1
    }

    fn attach(&mut self, idx: usize, parent: Option<usize>) {
        self.parent[idx] = parent;
        match parent {
            Some(p) => self.kids[p].push(idx),
            None => self.roots.push(idx),
        }
    }

    fn leaf(&mut self, kind: OutlineKind, title: String, rel: &str, line: u32) -> usize {
        let idx = self.make(kind, LEAF_LEVEL, title, rel, line, false);
        let parent = self.sections.last().copied();
        self.attach(idx, parent);
        idx
    }

    fn section(
        &mut self,
        kind: OutlineKind,
        level: u32,
        title: String,
        rel: &str,
        line: u32,
        starred: bool,
    ) {
        self.float = None;
        while let Some(&top) = self.sections.last() {
            if self.arena[top].level >= level {
                self.sections.pop();
            } else {
                break;
            }
        }
        let idx = self.make(kind, level, title, rel, line, starred);
        let parent = self.sections.last().copied();
        self.attach(idx, parent);
        self.sections.push(idx);
    }

    fn finish(mut self) -> Vec<OutlineNode> {
        fn take(b: &mut Builder, idx: usize) -> OutlineNode {
            let kids = std::mem::take(&mut b.kids[idx]);
            let mut n = b.arena[idx].clone();
            n.children = kids.into_iter().map(|k| take(b, k)).collect();
            n
        }
        let roots = std::mem::take(&mut self.roots);
        roots.into_iter().map(|r| take(&mut self, r)).collect()
    }
}

#[derive(Debug)]
enum Event {
    Cmd {
        pos: usize,
        name: String,
        end: usize,
    },
    Todo {
        pos: usize,
        line: u32,
        text: String,
    },
}

fn todo_from_comment(c: &str) -> Option<String> {
    let t = c.trim_start_matches('%').trim();
    for p in ["TODO", "Todo", "todo", "FIXME", "Fixme"] {
        if let Some(rest) = t.strip_prefix(p) {
            if rest.starts_with(|ch: char| ch.is_alphanumeric()) {
                return None;
            }
            let r = rest.trim_start_matches([':', ' ', '-']).trim();
            return Some(if r.is_empty() {
                p.to_uppercase()
            } else {
                r.to_string()
            });
        }
    }
    None
}

struct Walker<'a> {
    src: &'a dyn SourceSet,
    b: Builder,
    visited: HashSet<String>,
    in_preamble: bool,
    preamble: Option<usize>,
}

impl<'a> Walker<'a> {
    fn walk_file(&mut self, rel: &str, base: &str, depth: usize) {
        if depth > 64 || !self.visited.insert(rel.to_ascii_lowercase()) {
            return;
        }
        let Some(text) = self.src.text(rel) else {
            return;
        };
        let ct = CodeText::new(&text);
        let code = ct.code.as_str();
        let mut events: Vec<Event> = Vec::new();
        for pos in crate::includes::memchr_iter(code) {
            // Ignore `\\` (saut de ligne) : le `\` suivant n'est pas une commande.
            if pos > 0
                && code.as_bytes()[pos - 1] == b'\\'
                && (pos < 2 || code.as_bytes()[pos - 2] != b'\\')
            {
                continue;
            }
            let (name, end) = command_at(code, pos + 1);
            if name.is_empty() {
                continue;
            }
            events.push(Event::Cmd {
                pos,
                name: name.to_string(),
                end,
            });
        }
        for (line, c) in &ct.comments {
            if let Some(t) = todo_from_comment(c) {
                let lstart = ct.line_starts[(*line - 1) as usize];
                let next = ct
                    .line_starts
                    .get(*line as usize)
                    .copied()
                    .unwrap_or(code.len());
                events.push(Event::Todo {
                    pos: next.saturating_sub(1).max(lstart),
                    line: *line,
                    text: t,
                });
            }
        }
        events.sort_by_key(|e| match e {
            Event::Cmd { pos, .. } | Event::Todo { pos, .. } => *pos,
        });
        let includer_dir = parent_dir(rel).to_string();
        for ev in events {
            match ev {
                Event::Todo { line, text, .. } => {
                    self.b.leaf(
                        OutlineKind::Todo,
                        truncate_chars(&text, CAPTION_MAX),
                        rel,
                        line,
                    );
                }
                Event::Cmd { pos, name, end } => {
                    let line = ct.line_of(pos);
                    self.command(rel, base, &includer_dir, code, &name, end, line, pos, depth);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn command(
        &mut self,
        rel: &str,
        base: &str,
        includer_dir: &str,
        code: &str,
        name: &str,
        end: usize,
        line: u32,
        pos: usize,
        depth: usize,
    ) {
        if let Some((kind, level)) = section_level(name) {
            if self.in_preamble {
                return;
            }
            let (starred, p) = skip_star_and_optionals(code, end);
            let title = read_group(code, p)
                .map(|(t, _)| clean_title(t))
                .unwrap_or_default();
            self.b.section(kind, level, title, rel, line, starred);
            return;
        }
        match name {
            "documentclass" => {
                let mut p = end;
                while let Some((_, p2)) = read_optional(code, p) {
                    p = p2;
                }
                let cls = read_group(code, p)
                    .map(|(t, _)| t.trim().to_string())
                    .unwrap_or_default();
                if self.preamble.is_none() {
                    let idx = self.b.make(
                        OutlineKind::Preamble,
                        0,
                        "Préambule".into(),
                        rel,
                        line,
                        false,
                    );
                    self.b.attach(idx, None);
                    self.preamble = Some(idx);
                    self.in_preamble = true;
                }
                let idx = self
                    .b
                    .make(OutlineKind::Documentclass, 1, cls, rel, line, false);
                self.b.attach(idx, self.preamble);
            }
            "usepackage" | "RequirePackage" if self.in_preamble => {
                let mut p = end;
                while let Some((_, p2)) = read_optional(code, p) {
                    p = p2;
                }
                if let Some((list, _)) = read_group(code, p) {
                    for pkg in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                        let sty = crate::includes::join_rel(includer_dir, &format!("{pkg}.sty"))
                            .filter(|p| self.src.exists(p))
                            .or_else(|| {
                                crate::includes::join_rel(base, &format!("{pkg}.sty"))
                                    .filter(|p| self.src.exists(p))
                            });
                        let kind = if sty.is_some() {
                            OutlineKind::LocalSty
                        } else {
                            OutlineKind::Package
                        };
                        let idx = self.b.make(
                            kind,
                            1,
                            pkg.to_string(),
                            sty.as_deref().unwrap_or(rel),
                            if sty.is_some() { 1 } else { line },
                            false,
                        );
                        self.b.attach(idx, self.preamble);
                    }
                }
            }
            "begin" => {
                let Some((env, _)) = read_group(code, end) else {
                    return;
                };
                let env = env.trim();
                if env == "document" {
                    self.in_preamble = false;
                    return;
                }
                if self.in_preamble {
                    return;
                }
                let kind = match env {
                    "figure" | "figure*" | "wrapfigure" | "sidewaysfigure" => OutlineKind::Figure,
                    "table" | "table*" | "wraptable" | "sidewaystable" => OutlineKind::Table,
                    _ => return,
                };
                let idx = self.b.leaf(kind, String::new(), rel, line);
                self.b.float = Some(idx);
            }
            "end" => {
                if let Some((env, _)) = read_group(code, end)
                    && matches!(
                        env.trim(),
                        "figure"
                            | "figure*"
                            | "wrapfigure"
                            | "sidewaysfigure"
                            | "table"
                            | "table*"
                            | "wraptable"
                            | "sidewaystable"
                    )
                    && let Some(f) = self.b.float.take()
                    && self.b.arena[f].title.is_empty()
                {
                    self.b.arena[f].title = "(sans légende)".into();
                }
            }
            "caption" => {
                if let Some(f) = self.b.float {
                    let (_, p) = skip_star_and_optionals(code, end);
                    if let Some((t, _)) = read_group(code, p)
                        && self.b.arena[f].title.is_empty()
                    {
                        self.b.arena[f].title = truncate_chars(&clean_title(t), CAPTION_MAX);
                    }
                }
            }
            "label" => {
                if self.in_preamble {
                    return;
                }
                let Some((l, _)) = read_group(code, end) else {
                    return;
                };
                let idx = self.b.make(
                    OutlineKind::Label,
                    LEAF_LEVEL,
                    l.trim().to_string(),
                    rel,
                    line,
                    false,
                );
                let parent = self.b.float.or(self.b.sections.last().copied());
                self.b.attach(idx, parent);
            }
            "todo" => {
                let (_, p) = skip_star_and_optionals(code, end);
                if let Some((t, _)) = read_group(code, p) {
                    self.b.leaf(
                        OutlineKind::Todo,
                        truncate_chars(&clean_title(t), CAPTION_MAX),
                        rel,
                        line,
                    );
                }
            }
            "appendix" if !self.in_preamble => {
                self.b.sections.clear();
                self.b.float = None;
                // L'annexe se comporte comme une partie : les chapitres suivants en sont les enfants.
                let idx = self
                    .b
                    .make(OutlineKind::Appendix, 0, "Annexes".into(), rel, line, false);
                self.b.attach(idx, None);
                self.b.sections.push(idx);
            }
            "input" | "include" | "subfile" | "import" | "subimport" | "inputfrom"
            | "includefrom" | "subinputfrom" | "subincludefrom" => {
                // Réutilise le balayage d'inclusions sur la portion de code de la commande.
                let snippet_end = (end + 512).min(code.len());
                let mut snippet_end = snippet_end;
                while !code.is_char_boundary(snippet_end) {
                    snippet_end -= 1;
                }
                let incs: Vec<RawInclude> = crate::includes::scan_includes(&code[pos..snippet_end]);
                let Some(mut inc) = incs.into_iter().next() else {
                    return;
                };
                inc.line = line;
                if inc.kind == IncludeKind::Bibliography {
                    return;
                }
                let exists = |p: &str| self.src.exists(p);
                let resolved = resolve(&inc, base, includer_dir, &exists);
                let title = match &resolved {
                    Some((p, _)) => p.clone(),
                    None => inc.arg.clone(),
                };
                if self.in_preamble {
                    // Fichier de macros inclus dans le préambule.
                    if let Some((p, nb)) = resolved {
                        let idx = self
                            .b
                            .make(OutlineKind::Include, 1, title, rel, line, false);
                        self.b.attach(idx, self.preamble);
                        self.walk_file(&p, &nb, depth + 1);
                    }
                    return;
                }
                self.b.leaf(OutlineKind::Include, title, rel, line);
                if let Some((p, nb)) = resolved {
                    self.walk_file(&p, &nb, depth + 1);
                }
            }
            _ => {}
        }
    }
}

/// Construit le plan à partir de la racine `root` (chemin relatif au projet).
pub fn build_outline(root: &str, sources: &dyn SourceSet) -> Vec<OutlineNode> {
    let mut w = Walker {
        src: sources,
        b: Builder::new(),
        visited: HashSet::new(),
        in_preamble: false,
        preamble: None,
    };
    let base = parent_dir(root).to_string();
    w.walk_file(root, &base, 0);
    w.b.finish()
}

/// Parcourt le plan en profondeur.
pub fn flatten(nodes: &[OutlineNode]) -> Vec<&OutlineNode> {
    let mut out = Vec::new();
    fn rec<'a>(n: &'a [OutlineNode], out: &mut Vec<&'a OutlineNode>) {
        for x in n {
            out.push(x);
            rec(&x.children, out);
        }
    }
    rec(nodes, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todo_comments() {
        assert_eq!(
            todo_from_comment(" TODO: relire").as_deref(),
            Some("relire")
        );
        assert_eq!(todo_from_comment(" todo"), Some("TODO".into()));
        assert_eq!(todo_from_comment(" Todos du jour"), None);
    }
}
