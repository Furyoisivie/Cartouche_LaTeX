// SPDX-License-Identifier: GPL-3.0-or-later
//! Requêtes avant (source vers PDF, SYN-02) et inverse (PDF vers source, SYN-03).

use crate::index::SynctexIndex;
use crate::model::*;

/// Rayon de recherche d'une ligne voisine quand la ligne demandée n'a pas de boîte.
pub const NEAR_LINE_RADIUS: u32 = 5;

/// Résultat d'une requête avant.
#[derive(Debug, Clone, PartialEq)]
pub struct ForwardResult {
    pub rects: Vec<Rect>,
    /// Ligne effectivement utilisée (différente si repli sur une ligne voisine).
    pub used_line: Option<u32>,
}

impl SynctexIndex {
    fn line_nodes(&self, tags: &[u32], line: u32) -> Vec<u32> {
        let mut v = Vec::new();
        for &t in tags {
            if let Some(n) = self.by_line.get(&(t, line)) {
                v.extend_from_slice(n);
            }
        }
        v
    }

    /// Rectangles d'une ligne : boîtes horizontales de cette ligne ; à défaut,
    /// boîtes horizontales parentes des nœuds (glue, kern, math) de cette ligne ;
    /// à défaut, boîtes verticales.
    fn rects_for_nodes(&self, ids: &[u32]) -> Vec<Rect> {
        let mut hboxes: Vec<u32> = Vec::new();
        let mut vboxes: Vec<u32> = Vec::new();
        for &i in ids {
            let n = &self.nodes[i as usize];
            match n.kind {
                NodeKind::HBox | NodeKind::VoidHBox => hboxes.push(i),
                NodeKind::VBox | NodeKind::VoidVBox | NodeKind::Form => vboxes.push(i),
                _ => {
                    if let Some(p) = n.parent {
                        let pn = &self.nodes[p as usize];
                        if pn.kind.is_horizontal_box() {
                            hboxes.push(p);
                        }
                    }
                }
            }
        }
        hboxes.sort_unstable();
        hboxes.dedup();
        let chosen = if hboxes.is_empty() { vboxes } else { hboxes };
        let mut rects: Vec<Rect> = chosen
            .iter()
            .map(|&i| &self.nodes[i as usize])
            .filter(|n| n.width.abs() > 0.0 || n.height + n.depth > 0.0)
            .map(|n| (n.page, n.v, n.rect()))
            .fold(
                Vec::<(u32, f64, Rect)>::new(),
                |mut acc, (page, base, r)| {
                    // Fusion par page et par ligne de base (tolérance 0,5 pt).
                    if let Some(e) = acc
                        .iter_mut()
                        .find(|(p, b, _)| *p == page && (b - base).abs() < 0.5)
                    {
                        e.2 = e.2.union(&r);
                    } else {
                        acc.push((page, base, r));
                    }
                    acc
                },
            )
            .into_iter()
            .map(|(_, _, r)| r)
            .collect();
        // Supprime les rectangles entièrement contenus dans un autre.
        let all = rects.clone();
        rects.retain(|r| {
            !all.iter().any(|o| {
                o != r && o.contains_rect(r) && (o.width * o.height) > (r.width * r.height)
            })
        });
        rects.sort_by(|a, b| {
            a.page
                .cmp(&b.page)
                .then(a.y.total_cmp(&b.y))
                .then(a.x.total_cmp(&b.x))
        });
        rects
    }

    /// Boîtes horizontales dont le contenu appartient majoritairement à la ligne.
    fn majority_rects(&self, tags: &[u32], line: u32) -> Vec<Rect> {
        let mut ids: Vec<u32> = Vec::new();
        for &t in tags {
            if let Some(v) = self.by_hbox_line.get(&(t, line)) {
                ids.extend_from_slice(v);
            }
        }
        self.rects_for_nodes(&ids)
    }

    /// Lignes candidates : la ligne, puis les voisines (suivante d'abord :
    /// une ligne vide ou un commentaire renvoie au texte qui suit).
    fn neighbours(line: u32) -> impl Iterator<Item = u32> {
        std::iter::once(line).chain(
            (1..=NEAR_LINE_RADIUS)
                .flat_map(move |d| [line.saturating_add(d), line.saturating_sub(d)])
                .filter(|&c| c > 0),
        )
    }

    /// Requête avant pour `(tags du fichier, ligne)`.
    ///
    /// Comme le binaire `synctex` : lignes de texte dont la ligne source est
    /// majoritaire ; une ligne sans sortie (ligne vide, commentaire) renvoie au
    /// texte qui suit, puis à celui qui précède, dans un rayon de 5 lignes.
    pub fn forward_tags(&self, tags: &[u32], line: u32) -> ForwardResult {
        // Boîte vide étiquetée exactement sur la ligne (image `\includegraphics`, règle).
        let exact: Vec<u32> = self
            .line_nodes(tags, line)
            .into_iter()
            .filter(|&i| self.nodes[i as usize].kind == NodeKind::VoidHBox)
            .collect();
        if self.majority_rects(tags, line).is_empty() && !exact.is_empty() {
            return ForwardResult {
                rects: self.rects_for_nodes(&exact),
                used_line: Some(line),
            };
        }
        for cand in Self::neighbours(line) {
            let r = self.majority_rects(tags, cand);
            if !r.is_empty() {
                return ForwardResult {
                    rects: r,
                    used_line: Some(cand),
                };
            }
        }
        // Boîtes étiquetées directement (boîtes vides, figures, sorties sans feuilles).
        for cand in Self::neighbours(line) {
            let r = self.rects_for_nodes(&self.line_nodes(tags, cand));
            if !r.is_empty() {
                return ForwardResult {
                    rects: r,
                    used_line: Some(cand),
                };
            }
        }
        ForwardResult {
            rects: Vec::new(),
            used_line: None,
        }
    }

    /// Requête avant par chemin (normalisé comme les entrées `Input:`).
    pub fn forward(&self, path: &str, line: u32, case_insensitive: bool) -> ForwardResult {
        let tags = self.tags_for_path(path, case_insensitive);
        if tags.is_empty() {
            return ForwardResult {
                rects: Vec::new(),
                used_line: None,
            };
        }
        self.forward_tags(&tags, line)
    }

    fn hit(&self, n: &Node) -> Option<InverseHit> {
        let inp = self.input_by_tag(n.tag)?;
        Some(InverseHit {
            tag: n.tag,
            path: inp.path.clone(),
            line: n.line,
            column: n.column,
        })
    }

    /// Requête inverse au point `(x, y)` de la page `page` (points PDF, origine en haut à gauche).
    pub fn inverse(&self, page: u32, x: f64, y: f64) -> Option<InverseHit> {
        if page == 0 || page as usize > self.by_page.len() {
            return None;
        }
        let ids = &self.by_page[page as usize - 1];
        // Boîte la plus profonde qui contient le point (préférence aux boîtes horizontales).
        let mut best: Option<u32> = None;
        for &i in ids {
            let n = &self.nodes[i as usize];
            if !n.kind.is_box() || n.line == 0 || !n.contains(x, y) {
                continue;
            }
            best = match best {
                None => Some(i),
                Some(b) => {
                    let bn = &self.nodes[b as usize];
                    let better = n.level > bn.level
                        || (n.level == bn.level
                            && n.kind.is_horizontal_box()
                            && !bn.kind.is_horizontal_box())
                        || (n.level == bn.level
                            && (n.width * (n.height + n.depth))
                                < (bn.width * (bn.height + bn.depth)));
                    if better { Some(i) } else { Some(b) }
                }
            };
        }
        if let Some(b) = best {
            // Affinage : nœud enfant de la boîte le plus proche horizontalement du point.
            let mut child: Option<(f64, u32)> = None;
            for &i in ids {
                let n = &self.nodes[i as usize];
                if n.parent != Some(b) || n.line == 0 || n.kind.is_box() {
                    continue;
                }
                // Nœuds à gauche du point d'abord (le texte cliqué commence avant x).
                let d = if n.h <= x {
                    x - n.h
                } else {
                    (n.h - x) + 10_000.0
                };
                if child.is_none_or(|(cd, _)| d < cd) {
                    child = Some((d, i));
                }
            }
            let n = match child {
                Some((_, c)) => &self.nodes[c as usize],
                None => &self.nodes[b as usize],
            };
            return self.hit(n);
        }
        // Repli : nœud de la page dont la ligne de base est la plus proche verticalement puis horizontalement.
        let mut best: Option<(f64, f64, u32)> = None;
        for &i in ids {
            let n = &self.nodes[i as usize];
            if n.line == 0 || (n.kind == NodeKind::VBox && n.level == 0) {
                continue;
            }
            let dy = (n.v - y).abs();
            let dx = if x < n.left() {
                n.left() - x
            } else if x > n.right() {
                x - n.right()
            } else {
                0.0
            };
            if best.is_none_or(|(by, bx, _)| dy < by - 0.01 || ((dy - by).abs() <= 0.01 && dx < bx))
            {
                best = Some((dy, dx, i));
            }
        }
        best.and_then(|(_, _, i)| self.hit(&self.nodes[i as usize]))
    }

    /// Lignes ayant une sortie pour un tag (diagnostic, tests).
    pub fn lines_with_output(&self, tag: u32) -> &[u32] {
        self.lines_of_tag
            .get(&tag)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }
}
