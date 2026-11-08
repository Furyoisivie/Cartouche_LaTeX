// SPDX-License-Identifier: GPL-3.0-or-later
//! Accès aux sources du projet pour `texmeta` : disque + tampons non enregistrés.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;

use texmeta::SourceSet;

pub struct ProjectSources<'a> {
    pub root_dir: PathBuf,
    /// Index des fichiers (chemins relatifs).
    pub files: &'a [String],
    pub overlay: &'a HashMap<String, String>,
}

impl ProjectSources<'_> {
    fn find(&self, rel: &str) -> Option<&String> {
        self.files.iter().find(|f| f.as_str() == rel).or_else(|| {
            if cfg!(windows) {
                self.files.iter().find(|f| f.eq_ignore_ascii_case(rel))
            } else {
                None
            }
        })
    }
}

impl SourceSet for ProjectSources<'_> {
    fn tex_files(&self) -> Vec<String> {
        self.files
            .iter()
            .filter(|f| f.to_ascii_lowercase().ends_with(".tex"))
            .cloned()
            .collect()
    }
    fn exists(&self, rel: &str) -> bool {
        self.overlay.contains_key(rel) || self.find(rel).is_some()
    }
    fn text(&self, rel: &str) -> Option<Cow<'_, str>> {
        if let Some(t) = self.overlay.get(rel) {
            return Some(Cow::Borrowed(t.as_str()));
        }
        let real = self.find(rel)?;
        let bytes = std::fs::read(self.root_dir.join(real)).ok()?;
        if bytes.len() as u64 > crate::files::MAX_READ {
            return None;
        }
        crate::files::textfile::decode(&bytes, None)
            .ok()
            .map(|d| Cow::Owned(d.text))
    }
}
