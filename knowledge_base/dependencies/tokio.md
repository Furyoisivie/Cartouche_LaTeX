---
name: tokio
kind: crate
version_pinned: 1.54.1
license: MIT
upstream: https://tokio.rs
repo: https://github.com/tokio-rs/tokio
maintained: true
last_release_at: 2026-10-21
alternatives: [smol, async-std]
security_notes: aucun
performance_notes: runtime multi-thread
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible ; socle de tauri et reqwest
our_use: runtime asynchrone : compilation, processus, minuteries, E/S
decision: retenu
---
# tokio

Runtime asynchrone : compilation, processus, minuteries, E/S.

- Déclarée par : `cartouche`.
- Version résolue : 1.54.1 ; dernière version stable publiée : 1.54.1 (2026-10-21).
- Utilisée dans : `src-tauri/src/app.rs`, `src-tauri/src/compile/runner.rs`, `src-tauri/src/compile/service.rs`, `src-tauri/src/compile/stall.rs`, `src-tauri/src/ext/edits.rs`, `src-tauri/src/ipc/commands/app.rs`, `src-tauri/src/ipc/commands/compile.rs`, `src-tauri/src/ipc/commands/fs.rs`, ….
