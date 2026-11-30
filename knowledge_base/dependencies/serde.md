---
name: serde
kind: crate
version_pinned: 1.0.229
license: MIT OR Apache-2.0
upstream: https://serde.rs
repo: https://github.com/serde-rs/serde
maintained: true
last_release_at: 2026-07-18
alternatives: [miniserde, nanoserde]
security_notes: aucun
performance_notes: négligeable à l'exécution, coût de compilation des derive
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible
our_use: sérialisation de tous les types IPC, réglages, traces d'audit
decision: retenu
---
# serde

Sérialisation de tous les types IPC, réglages, traces d'audit.

- Déclarée par : `cartouche`, `cartouche-audit`, `kb`, `synctex`, `texlog`, `texmeta`.
- Version résolue : 1.0.229 ; dernière version stable publiée : 1.0.229 (2026-07-18).
- Utilisée dans : `src-tauri/src/chat_store/mod.rs`, `src-tauri/src/ipc/error.rs`, `src-tauri/src/ipc/events.rs`, `src-tauri/src/ipc/examples.rs`, `src-tauri/src/ipc/types.rs`, `src-tauri/src/ollama/client.rs`, `src-tauri/src/project/recent.rs`, `src-tauri/src/provider/anthropic.rs`, ….
