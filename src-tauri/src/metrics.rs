// SPDX-License-Identifier: GPL-3.0-or-later
//! Mesures locales (section 6) : marques du frontend, mémoire du cœur et des
//! processus WebView2 descendants. Aucune télémétrie réseau.

use parking_lot::Mutex;

use crate::ipc::types::*;

#[derive(Default)]
pub struct Metrics {
    marks: Mutex<Vec<MetricMark>>,
    /// Durée entre la fin du processus moteur et `pdfPainted:<buildId>` (PERF-04).
    pub last_overhead_ms: Mutex<Option<u64>>,
    /// buildId -> finishedAtMs, pour calculer le surcoût.
    finished: Mutex<Vec<(String, i64)>>,
}

pub const MAX_MARKS: usize = 2000;

impl Metrics {
    pub fn report(&self, marks: Vec<MetricMark>) {
        let fin = self.finished.lock().clone();
        for m in &marks {
            if let Some(id) = m.name.strip_prefix("pdfPainted:")
                && let Some((_, at)) = fin.iter().find(|(b, _)| b == id)
            {
                *self.last_overhead_ms.lock() = Some((m.at_ms - *at as f64).max(0.0) as u64);
            }
        }
        let mut v = self.marks.lock();
        v.extend(marks);
        let over = v.len().saturating_sub(MAX_MARKS);
        if over > 0 {
            v.drain(..over);
        }
    }

    pub fn note_build(&self, build_id: &str, finished_at_ms: i64) {
        let mut f = self.finished.lock();
        f.push((build_id.to_string(), finished_at_ms));
        if f.len() > 8 {
            f.remove(0);
        }
    }

    pub fn marks(&self) -> Vec<MetricMark> {
        self.marks.lock().clone()
    }
}

/// RSS du processus courant et des processus `msedgewebview2` descendants.
pub fn memory() -> (u64, Option<u64>) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let me = sysinfo::get_current_pid().ok();
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    let core = me
        .and_then(|p| sys.process(p))
        .map(|p| p.memory())
        .unwrap_or(0);
    let Some(me) = me else { return (core, None) };
    let mut total = 0u64;
    let mut found = false;
    let mut frontier = vec![me];
    let mut seen = std::collections::HashSet::new();
    while let Some(p) = frontier.pop() {
        for (pid, proc_) in sys.processes() {
            if proc_.parent() == Some(p) && seen.insert(*pid) {
                frontier.push(*pid);
                let name = proc_.name().to_string_lossy().to_ascii_lowercase();
                if name.starts_with("msedgewebview2")
                    || name.starts_with("webkitwebprocess")
                    || name.starts_with("webkitnetworkprocess")
                {
                    total += proc_.memory();
                    found = true;
                }
            }
        }
    }
    (core, found.then_some(total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overhead() {
        let m = Metrics::default();
        m.note_build("b1", 1000);
        m.report(vec![
            MetricMark {
                name: "pdfPainted:b1".into(),
                at_ms: 1180.5,
            },
            MetricMark {
                name: "firstPaint".into(),
                at_ms: 5.0,
            },
        ]);
        assert_eq!(*m.last_overhead_ms.lock(), Some(180));
        assert_eq!(m.marks().len(), 2);
        let (core, _) = memory();
        assert!(core > 0);
    }
}
