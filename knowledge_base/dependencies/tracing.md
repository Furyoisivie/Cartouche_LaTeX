---
name: tracing
kind: crate
version_pinned: 0.1.44
license: MIT
upstream: https://tokio.rs
repo: https://github.com/tokio-rs/tracing
maintained: true
last_release_at: 2025-12-18
alternatives: [log seul]
security_notes: aucun
performance_notes: négligeable si non abonné
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible
our_use: observabilité structurée de l'application, de kb et de l'audit
decision: retenu
---
# tracing

Observabilité structurée de l'application, de kb et de l'audit.

- Déclarée par : `cartouche`, `cartouche-audit`, `kb`.
- Version résolue : 0.1.44 ; dernière version stable publiée : 0.1.44 (2025-12-18).
- Utilisée dans : `src-tauri/src/compile/service.rs`, `src-tauri/src/fs_watch/mod.rs`, `src-tauri/src/ipc/events.rs`, `src-tauri/src/kb/mod.rs`, `src-tauri/src/provider/manager.rs`, `src-tauri/src/state.rs`, `crates/kb/src/ingest.rs`, `audit/src/llm.rs`, ….
