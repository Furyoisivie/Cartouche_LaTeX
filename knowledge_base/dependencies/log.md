---
name: log
kind: crate
version_pinned: 0.4.35
license: MIT OR Apache-2.0
upstream: https://github.com/rust-lang/log
repo: https://github.com/rust-lang/log
maintained: true
last_release_at: 2026-10-30
alternatives: [tracing seul]
security_notes: aucun
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible ; ne jamais réactiver le pont tracing-log (conflit avec tauri-plugin-log, voir P0.3)
our_use: façade de journalisation exigée par tauri-plugin-log
decision: retenu
---
# log

Façade de journalisation exigée par tauri-plugin-log.

- Déclarée par : `cartouche`.
- Version résolue : 0.4.35 ; dernière version stable publiée : 0.4.35 (2026-10-30).
- Utilisée dans : `src-tauri/src/app.rs`, `src-tauri/src/ipc/error.rs`, `src-tauri/src/tex_detect/mod.rs`.
