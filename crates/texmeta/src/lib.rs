// SPDX-License-Identifier: GPL-3.0-or-later
//! Analyse statique des sources LaTeX : commentaires magiques, inclusions,
//! plan et détection de la racine. Aucune E/S : le texte des fichiers est
//! fourni par un [`SourceSet`] (disque ou tampons non enregistrés).

pub mod includes;
pub mod magic;
pub mod outline;
pub mod root;
pub mod scan;

use std::borrow::Cow;
use std::collections::BTreeMap;

pub use includes::{IncludeGraph, IncludeKind, build_graph, normalize_rel, parent_dir};
pub use magic::{BibProgram, MagicComments, TexProgram, parse_magic};
pub use outline::{OutlineKind, OutlineNode, build_outline};
pub use root::{
    RootDetection, RootQuery, RootReason, detect_root, find_documentclass,
    should_redetect_on_active_change,
};

/// Accès aux fichiers du projet, par chemin relatif (`/`).
pub trait SourceSet {
    /// Fichiers `.tex` du projet (candidats racine).
    fn tex_files(&self) -> Vec<String>;
    /// Vrai si le fichier existe (comparaison insensible à la casse acceptée).
    fn exists(&self, rel: &str) -> bool;
    /// Texte du fichier (`None` s'il est absent ou illisible).
    fn text(&self, rel: &str) -> Option<Cow<'_, str>>;
}

/// Ensemble de sources en mémoire (tests, tampons).
#[derive(Debug, Clone, Default)]
pub struct MemSources {
    pub files: BTreeMap<String, String>,
    /// Fichiers existants sans texte (images, `.bib` non lus...).
    pub others: Vec<String>,
}

impl MemSources {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with(mut self, rel: &str, text: &str) -> Self {
        self.files.insert(rel.to_string(), text.to_string());
        self
    }
    pub fn other(mut self, rel: &str) -> Self {
        self.others.push(rel.to_string());
        self
    }
}

impl SourceSet for MemSources {
    fn tex_files(&self) -> Vec<String> {
        self.files
            .keys()
            .filter(|k| k.to_ascii_lowercase().ends_with(".tex"))
            .cloned()
            .collect()
    }
    fn exists(&self, rel: &str) -> bool {
        self.files.contains_key(rel)
            || self.others.iter().any(|o| o == rel)
            || self.files.keys().any(|k| k.eq_ignore_ascii_case(rel))
    }
    fn text(&self, rel: &str) -> Option<Cow<'_, str>> {
        self.files
            .get(rel)
            .or_else(|| {
                self.files
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(rel))
                    .map(|(_, v)| v)
            })
            .map(|s| Cow::Borrowed(s.as_str()))
    }
}
