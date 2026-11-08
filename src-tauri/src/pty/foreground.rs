// SPDX-License-Identifier: GPL-3.0-or-later
//! Processus enfant actif d'une session (« claude est en cours d'exécution, terminer ? »).

use crate::ipc::types::PtyForeground;

/// Descendants (récursifs) de `pid`, par `sysinfo`.
pub fn descendants(pid: u32) -> Vec<u32> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let mut out = Vec::new();
    let mut frontier = vec![pid];
    while let Some(p) = frontier.pop() {
        for (cpid, proc_) in sys.processes() {
            if proc_.parent().map(|x| x.as_u32()) == Some(p) {
                let c = cpid.as_u32();
                if !out.contains(&c) {
                    out.push(c);
                    frontier.push(c);
                }
            }
        }
    }
    out
}

/// Processus hôtes de console à ignorer (ConPTY).
fn is_host(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    matches!(n.as_str(), "conhost.exe" | "openconsole.exe" | "conhost")
}

pub fn detect(shell_pid: u32) -> PtyForeground {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let desc = descendants(shell_pid);
    if desc.is_empty() {
        return PtyForeground {
            running: false,
            name: None,
            pid: None,
        };
    }
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    // Enfant direct le plus récent qui n'est pas un hôte de console.
    let mut best: Option<(u64, u32, String)> = None;
    for pid in desc {
        if let Some(p) = sys.process(sysinfo::Pid::from_u32(pid)) {
            let name = p.name().to_string_lossy().into_owned();
            if is_host(&name) {
                continue;
            }
            let direct = p.parent().map(|x| x.as_u32()) == Some(shell_pid);
            if direct && best.as_ref().is_none_or(|(t, _, _)| p.start_time() >= *t) {
                best = Some((p.start_time(), pid, name));
            }
        }
    }
    match best {
        Some((_, pid, name)) => PtyForeground {
            running: true,
            name: Some(name.trim_end_matches(".exe").to_string()),
            pid: Some(pid),
        },
        None => PtyForeground {
            running: false,
            name: None,
            pid: None,
        },
    }
}
