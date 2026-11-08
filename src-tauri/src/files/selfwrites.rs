// SPDX-License-Identifier: GPL-3.0-or-later
//! Registre des auto-écritures (FS-06) : chemin + hash, valable 2 s.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

pub const WINDOW: Duration = Duration::from_secs(2);

/// Écritures récentes d'un chemin : (hash, instant).
type Recent = Vec<(Option<String>, Instant)>;

#[derive(Default)]
pub struct SelfWrites {
    inner: Mutex<HashMap<String, Recent>>,
}

fn key(rel: &str) -> String {
    if cfg!(windows) {
        rel.to_lowercase()
    } else {
        rel.to_string()
    }
}

impl SelfWrites {
    pub fn new() -> Self {
        Self::default()
    }

    /// Enregistre une écriture de l'application. `hash = None` : création,
    /// suppression ou renommage (reconnu sur le seul chemin).
    pub fn record(&self, rel: &str, hash: Option<String>) {
        let mut m = self.inner.lock();
        let now = Instant::now();
        let v = m.entry(key(rel)).or_default();
        v.retain(|(_, t)| now.duration_since(*t) < WINDOW);
        v.push((hash, now));
    }

    /// Vrai si l'événement disque `(rel, hash)` correspond à une auto-écriture récente.
    pub fn is_self(&self, rel: &str, hash: Option<&str>) -> bool {
        let mut m = self.inner.lock();
        let now = Instant::now();
        let Some(v) = m.get_mut(&key(rel)) else {
            return false;
        };
        v.retain(|(_, t)| now.duration_since(*t) < WINDOW);
        v.iter().any(|(h, _)| match (h.as_deref(), hash) {
            (Some(a), Some(b)) => a == b,
            (None, _) => true,
            (Some(_), None) => true,
        })
    }

    pub fn purge(&self) {
        let now = Instant::now();
        self.inner.lock().retain(|_, v| {
            v.retain(|(_, t)| now.duration_since(*t) < WINDOW);
            !v.is_empty()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_by_hash() {
        let s = SelfWrites::new();
        s.record("a.tex", Some("h1".into()));
        assert!(s.is_self("a.tex", Some("h1")));
        assert!(!s.is_self("a.tex", Some("h2")));
        assert!(!s.is_self("b.tex", Some("h1")));
        s.record("c.tex", None);
        assert!(s.is_self("c.tex", Some("zz")));
    }
}
