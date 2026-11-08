// SPDX-License-Identifier: GPL-3.0-or-later
//! Processus enfants : résolution des exécutables et lancement sans console.

pub mod resolve;
pub mod spawn;

use std::time::Duration;

/// Exécute un outil court (sonde `--version`) avec délai maximal, sans console.
/// Renvoie (code de sortie, stdout + stderr).
pub async fn run_probe(
    program: &std::path::Path,
    args: &[&str],
    timeout: Duration,
) -> Option<(Option<i32>, String)> {
    let spec = spawn::SpawnSpec {
        program: program.to_path_buf(),
        args: args.iter().map(|a| a.into()).collect(),
        cwd: std::env::temp_dir(),
        stdin_null: true,
        ..Default::default()
    };
    let child = spawn::spawn(&spec).ok()?;
    let fut = Box::into_pin(child.wait_with_output());
    match tokio::time::timeout(timeout, fut).await {
        Ok(Ok(out)) => {
            let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
            s.push_str(&String::from_utf8_lossy(&out.stderr));
            Some((out.status.code(), s))
        }
        // L'enfant est tué à la destruction (`kill_on_drop`).
        _ => None,
    }
}
