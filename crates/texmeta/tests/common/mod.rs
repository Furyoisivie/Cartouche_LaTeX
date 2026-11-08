// SPDX-License-Identifier: GPL-3.0-or-later
//! Sources lues depuis un dossier de fixtures.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use texmeta::SourceSet;

pub struct DirSources {
    pub root: PathBuf,
    pub files: Vec<String>,
}

impl DirSources {
    pub fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name);
        let mut files = Vec::new();
        fn rec(base: &Path, dir: &Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    rec(base, &p, out);
                } else {
                    out.push(
                        p.strip_prefix(base)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        rec(&root, &root, &mut files);
        files.sort();
        Self { root, files }
    }
}

impl SourceSet for DirSources {
    fn tex_files(&self) -> Vec<String> {
        self.files
            .iter()
            .filter(|f| f.ends_with(".tex"))
            .cloned()
            .collect()
    }
    fn exists(&self, rel: &str) -> bool {
        self.files.iter().any(|f| f == rel)
    }
    fn text(&self, rel: &str) -> Option<Cow<'_, str>> {
        std::fs::read_to_string(self.root.join(rel))
            .ok()
            .map(Cow::Owned)
    }
}
