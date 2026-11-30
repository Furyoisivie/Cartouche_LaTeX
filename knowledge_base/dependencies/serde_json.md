---
name: serde_json
kind: crate
version_pinned: 1.0.154
license: MIT OR Apache-2.0
upstream: https://github.com/serde-rs/json
repo: https://github.com/serde-rs/json
maintained: true
last_release_at: 2026-10-11
alternatives: [simd-json, sonic-rs]
security_notes: aucun
performance_notes: suffisant pour les volumes IPC
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible
our_use: JSON de l'IPC, des réglages, du chat_store et des rapports d'audit
decision: retenu
---
# serde_json

JSON de l'IPC, des réglages, du chat_store et des rapports d'audit.

- Déclarée par : `cartouche`, `cartouche-audit`, `kb`.
- Version résolue : 1.0.154 ; dernière version stable publiée : 1.0.154 (2026-10-11).
- Utilisée dans : `src-tauri/src/app.rs`, `src-tauri/src/chat_store/mod.rs`, `src-tauri/src/ext/agents.rs`, `src-tauri/src/files/mod.rs`, `src-tauri/src/ipc/commands/pty.rs`, `src-tauri/src/ipc/commands/settings.rs`, `src-tauri/src/ipc/error.rs`, `src-tauri/src/ipc/events.rs`, ….
