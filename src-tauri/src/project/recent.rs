// SPDX-License-Identifier: GPL-3.0-or-later
//! Projets récents (PRJ-07) : 20 entrées, `recent.json`.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ipc::types::RecentProject;

pub const MAX: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    path: String,
    name: String,
    opened_at_ms: i64,
    single_file: bool,
    /// Racine choisie explicitement (règle 1, mémorisée par projet).
    #[serde(default)]
    explicit_root: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Recents {
    items: Vec<Stored>,
}

fn same(a: &str, b: &str) -> bool {
    crate::files::paths::path_eq(a, b)
}

impl Recents {
    pub fn load(path: &Path) -> Self {
        let items = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<Stored>>(&b).ok())
            .unwrap_or_default();
        Self { items }
    }
    pub fn save(&self, path: &Path) {
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let text = serde_json::to_string_pretty(&self.items).unwrap_or_else(|_| "[]".into());
        let _ = crate::files::atomic::write_atomic(path, text.as_bytes());
    }
    pub fn touch(&mut self, path: &str, name: &str, single_file: bool, now: i64) {
        let explicit = self
            .items
            .iter()
            .find(|i| same(&i.path, path))
            .and_then(|i| i.explicit_root.clone());
        self.items.retain(|i| !same(&i.path, path));
        self.items.insert(
            0,
            Stored {
                path: path.into(),
                name: name.into(),
                opened_at_ms: now,
                single_file,
                explicit_root: explicit,
            },
        );
        self.items.truncate(MAX);
    }
    pub fn remove(&mut self, path: &str) {
        self.items.retain(|i| !same(&i.path, path));
    }
    pub fn explicit_root(&self, path: &str) -> Option<String> {
        self.items
            .iter()
            .find(|i| same(&i.path, path))
            .and_then(|i| i.explicit_root.clone())
    }
    pub fn set_explicit_root(&mut self, path: &str, root: Option<String>) {
        if let Some(i) = self.items.iter_mut().find(|i| same(&i.path, path)) {
            i.explicit_root = root;
        }
    }
    pub fn list(&self) -> Vec<RecentProject> {
        self.items
            .iter()
            .map(|i| RecentProject {
                path: i.path.clone(),
                name: i.name.clone(),
                opened_at_ms: i.opened_at_ms,
                single_file: i.single_file,
                exists: Path::new(&i.path).exists(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_and_order() {
        let mut r = Recents::default();
        for i in 0..25 {
            r.touch(&format!("/p/{i}"), "x", false, i);
        }
        let l = r.list();
        assert_eq!(l.len(), 20);
        assert_eq!(l[0].path, "/p/24");
        assert!(!l[0].exists);
        r.set_explicit_root("/p/24", Some("a.tex".into()));
        r.touch("/p/24", "x", false, 99);
        assert_eq!(r.explicit_root("/p/24").as_deref(), Some("a.tex"));
        r.remove("/p/24");
        assert_eq!(r.list().len(), 19);
    }
}
