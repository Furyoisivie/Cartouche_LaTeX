---
name: thiserror
kind: crate
version_pinned: 2.0.21
license: MIT OR Apache-2.0
upstream: https://github.com/dtolnay/thiserror
repo: https://github.com/dtolnay/thiserror
maintained: true
last_release_at: 2026-09-23
alternatives: [anyhow, snafu]
security_notes: aucun
performance_notes: zéro coût à l'exécution
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: doublon 1/2 dans le graphe (transitif), non réparable depuis le workspace
our_use: types d'erreur de l'IPC, de kb et de l'audit
decision: retenu
---
# thiserror

Types d'erreur de l'IPC, de kb et de l'audit.

- Déclarée par : `cartouche`, `cartouche-audit`, `kb`.
- Version résolue : 2.0.21 ; dernière version stable publiée : 2.0.21 (2026-09-23).
- Utilisée dans : `src-tauri/src/ipc/error.rs`, `crates/kb/src/lib.rs`, `audit/src/lib.rs`.
