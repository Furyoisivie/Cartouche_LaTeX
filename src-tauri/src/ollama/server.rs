// SPDX-License-Identifier: GPL-3.0-or-later
//! Lancement de `ollama serve` détaché (3.1 règle 5) : hors Job Object,
//! `DETACHED_PROCESS | CREATE_NO_WINDOW` sous Windows, `setsid` ailleurs.

use std::path::{Path, PathBuf};

use crate::proc::resolve::{RealFs, resolve_program};

pub fn find_binary() -> Option<PathBuf> {
    resolve_program(
        &RealFs,
        "ollama",
        &[
            "%LOCALAPPDATA%\\Programs\\Ollama\\ollama.exe",
            "/usr/local/bin/ollama",
            "/usr/bin/ollama",
        ],
    )
}

/// Lance le serveur ; renvoie le chemin du journal de la commande.
pub fn spawn_detached(bin: &Path, host: &str) -> std::io::Result<Option<PathBuf>> {
    let log = std::env::temp_dir().join("cartouche-ollama-serve.log");
    let out = std::fs::File::create(&log).ok();
    let mut cmd = std::process::Command::new(bin);
    cmd.arg("serve");
    // `OLLAMA_HOST` attend `hôte:port` sans schéma.
    let h = host
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches('/');
    if !h.is_empty() && h != "127.0.0.1:11434" {
        cmd.env("OLLAMA_HOST", h);
    }
    cmd.stdin(std::process::Stdio::null());
    match out.as_ref().and_then(|f| f.try_clone().ok()) {
        Some(f) => {
            cmd.stdout(f);
        }
        None => {
            cmd.stdout(std::process::Stdio::null());
        }
    }
    match out {
        Some(f) => {
            cmd.stderr(f);
        }
        None => {
            cmd.stderr(std::process::Stdio::null());
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let child = cmd.spawn()?;
    // Le processus n'est pas attendu : il survit à l'application.
    std::mem::forget(child);
    Ok(Some(log))
}
