// SPDX-License-Identifier: GPL-3.0-or-later
//! Types de l'index SyncTeX. Toutes les coordonnées sont en points PDF
//! (1/72 pouce), origine au coin supérieur gauche de la page, y vers le bas.

use serde::{Deserialize, Serialize};

/// Nature d'un enregistrement SyncTeX.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NodeKind {
    /// `[` ... `]`
    VBox,
    /// `(` ... `)`
    HBox,
    /// `v`
    VoidVBox,
    /// `h`
    VoidHBox,
    /// `k`
    Kern,
    /// `g`
    Glue,
    /// `$`
    Math,
    /// `x`
    Current,
    /// `<` ... `>`
    Form,
}

impl NodeKind {
    pub fn is_box(self) -> bool {
        matches!(
            self,
            NodeKind::VBox
                | NodeKind::HBox
                | NodeKind::VoidVBox
                | NodeKind::VoidHBox
                | NodeKind::Form
        )
    }
    pub fn is_horizontal_box(self) -> bool {
        matches!(self, NodeKind::HBox | NodeKind::VoidHBox)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Node {
    pub kind: NodeKind,
    pub tag: u32,
    pub line: u32,
    /// Colonne si SyncTeX la fournit (rare), sinon `None`.
    pub column: Option<u32>,
    pub page: u32,
    /// Point de référence (gauche de la ligne de base).
    pub h: f64,
    pub v: f64,
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    pub parent: Option<u32>,
    pub level: u16,
}

impl Node {
    pub fn left(&self) -> f64 {
        self.h.min(self.h + self.width)
    }
    pub fn right(&self) -> f64 {
        self.h.max(self.h + self.width)
    }
    pub fn top(&self) -> f64 {
        self.v - self.height.max(0.0)
    }
    pub fn bottom(&self) -> f64 {
        self.v + self.depth.max(0.0)
    }
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.left() && x <= self.right() && y >= self.top() && y <= self.bottom()
    }
    pub fn rect(&self) -> Rect {
        Rect {
            page: self.page,
            x: self.left(),
            y: self.top(),
            width: (self.right() - self.left()),
            height: self.bottom() - self.top(),
        }
    }
}

/// Rectangle en points PDF (TS : `PdfRect`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub page: u32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn right(&self) -> f64 {
        self.x + self.width
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }
    pub fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect {
            page: self.page,
            x,
            y,
            width: self.right().max(o.right()) - x,
            height: self.bottom().max(o.bottom()) - y,
        }
    }
    pub fn contains_rect(&self, o: &Rect) -> bool {
        let e = 0.01;
        self.page == o.page
            && o.x >= self.x - e
            && o.y >= self.y - e
            && o.right() <= self.right() + e
            && o.bottom() <= self.bottom() + e
    }
}

/// Fichier d'entrée déclaré par `Input:<tag>:<chemin>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputFile {
    pub tag: u32,
    /// Chemin tel qu'écrit dans le fichier SyncTeX.
    pub raw: String,
    /// Chemin normalisé (voir [`crate::normalize_path`]).
    pub path: String,
}

/// Résultat d'une requête inverse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InverseHit {
    pub tag: u32,
    pub path: String,
    pub line: u32,
    pub column: Option<u32>,
}

/// En-tête du fichier.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Preamble {
    pub version: u32,
    pub output: Option<String>,
    pub magnification: f64,
    pub unit: f64,
    pub x_offset: f64,
    pub y_offset: f64,
}
