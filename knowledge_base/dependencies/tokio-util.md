---
name: tokio-util
kind: crate
version_pinned: 0.7.20
license: MIT
upstream: https://tokio.rs
repo: https://github.com/tokio-rs/tokio
maintained: true
last_release_at: 2026-10-09
alternatives: [annulation maison]
security_notes: aucun
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible
our_use: CancellationToken pour annuler compilations et recherches
decision: retenu
---
# tokio-util

CancellationToken pour annuler compilations et recherches.

- Déclarée par : `cartouche`.
- Version résolue : 0.7.20 ; dernière version stable publiée : 0.7.20 (2026-10-09).
- Utilisée dans : `src-tauri/src/compile/direct.rs`, `src-tauri/src/compile/runner.rs`, `src-tauri/src/compile/service.rs`, `src-tauri/src/ipc/commands/env.rs`, `src-tauri/src/ipc/commands/search.rs`, `src-tauri/src/kb/mod.rs`, `src-tauri/src/ollama/client.rs`, `src-tauri/src/ollama/mod.rs`, ….
