// SPDX-License-Identifier: GPL-3.0-or-later
//! Index en mémoire : nœuds par page et par (fichier, ligne).

use std::collections::HashMap;

use crate::model::*;

/// Votes (tag, ligne) -> nombre de feuilles.
type Votes = HashMap<(u32, u32), u32>;

#[derive(Debug, Clone)]
pub struct SynctexIndex {
    pub preamble: Preamble,
    pub inputs: Vec<InputFile>,
    pub nodes: Vec<Node>,
    pub page_count: u32,
    /// Nœuds de chaque page (index dans `nodes`), page 1 à l'indice 0.
    pub(crate) by_page: Vec<Vec<u32>>,
    /// (tag, ligne) -> nœuds.
    pub(crate) by_line: HashMap<(u32, u32), Vec<u32>>,
    /// tag -> lignes triées ayant au moins un nœud.
    pub(crate) lines_of_tag: HashMap<u32, Vec<u32>>,
    /// (tag, ligne majoritaire des feuilles) -> boîtes horizontales. pdfTeX
    /// étiquette la boîte d'une ligne de paragraphe avec la ligne qui a fermé
    /// le paragraphe ; le contenu (glyphes, glue, kern) porte la vraie ligne.
    pub(crate) by_hbox_line: HashMap<(u32, u32), Vec<u32>>,
}

impl SynctexIndex {
    pub(crate) fn build(
        preamble: Preamble,
        inputs: Vec<InputFile>,
        nodes: Vec<Node>,
        page_count: u32,
    ) -> Self {
        let pages = page_count.max(nodes.iter().map(|n| n.page).max().unwrap_or(0)) as usize;
        let mut by_page = vec![Vec::new(); pages];
        let mut by_line: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
        for (i, n) in nodes.iter().enumerate() {
            if n.page >= 1 && (n.page as usize) <= pages {
                by_page[n.page as usize - 1].push(i as u32);
            }
            if n.line > 0 {
                by_line.entry((n.tag, n.line)).or_default().push(i as u32);
            }
        }
        // Ligne majoritaire des feuilles directes de chaque boîte horizontale.
        // Les feuilles qui portent la même ligne que la boîte (ligne de fermeture
        // du paragraphe) ne votent que s'il n'y en a pas d'autres.
        let mut votes: HashMap<u32, (Votes, Votes)> = HashMap::new();
        for n in &nodes {
            if n.line == 0 || n.kind.is_box() {
                continue;
            }
            if let Some(p) = n.parent {
                let pn = &nodes[p as usize];
                if pn.kind == NodeKind::HBox {
                    let e = votes.entry(p).or_default();
                    *e.1.entry((n.tag, n.line)).or_default() += 1;
                    if !(n.tag == pn.tag && n.line == pn.line) {
                        *e.0.entry((n.tag, n.line)).or_default() += 1;
                    }
                }
            }
        }
        let mut by_hbox_line: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
        for (hb, (others, all)) in votes {
            // Ligne de paragraphe (boîte horizontale dans une boîte verticale) : la ligne
            // de fermeture ne vote qu'en dernier recours. Boîtes imbriquées (maths) : vote complet.
            let hn = &nodes[hb as usize];
            let line_box = hn
                .parent
                .is_some_and(|g| nodes[g as usize].kind == NodeKind::VBox);
            let v = if others.is_empty() || !line_box {
                all
            } else {
                others
            };
            if let Some((key, _)) = v
                .into_iter()
                .max_by(|a, b| a.1.cmp(&b.1).then(b.0.1.cmp(&a.0.1)))
            {
                by_hbox_line.entry(key).or_default().push(hb);
            }
        }
        for v in by_hbox_line.values_mut() {
            v.sort_unstable();
        }
        let mut lines_of_tag: HashMap<u32, Vec<u32>> = HashMap::new();
        for &(tag, line) in by_line.keys() {
            lines_of_tag.entry(tag).or_default().push(line);
        }
        for v in lines_of_tag.values_mut() {
            v.sort_unstable();
        }
        Self {
            preamble,
            inputs,
            nodes,
            page_count: pages as u32,
            by_page,
            by_line,
            lines_of_tag,
            by_hbox_line,
        }
    }

    pub fn input_by_tag(&self, tag: u32) -> Option<&InputFile> {
        self.inputs.iter().find(|i| i.tag == tag)
    }

    /// Tags dont le chemin normalisé correspond à `path` (déjà normalisé).
    pub fn tags_for_path(&self, path: &str, case_insensitive: bool) -> Vec<u32> {
        let eq = |a: &str, b: &str| {
            if case_insensitive {
                a == b || a.to_lowercase() == b.to_lowercase()
            } else {
                a == b
            }
        };
        let exact: Vec<u32> = self
            .inputs
            .iter()
            .filter(|i| eq(&i.path, path))
            .map(|i| i.tag)
            .collect();
        if !exact.is_empty() {
            return exact;
        }
        // Repli : correspondance par suffixe de chemin (chemins relatifs ou dossiers différents).
        let suffix = |full: &str, part: &str| {
            let (f, p) = if case_insensitive {
                (full.to_lowercase(), part.to_lowercase())
            } else {
                (full.to_string(), part.to_string())
            };
            f == p || f.ends_with(&format!("/{p}")) || p.ends_with(&format!("/{f}"))
        };
        self.inputs
            .iter()
            .filter(|i| suffix(&i.path, path))
            .map(|i| i.tag)
            .collect()
    }
}
