---
name: tauri-plugin-log
kind: crate
version_pinned: 2.10.1
license: Apache-2.0 OR MIT
upstream: https://github.com/tauri-apps/plugins-workspace
repo: https://github.com/tauri-apps/plugins-workspace
maintained: true
last_release_at: 2026-11-10
alternatives: [tracing-subscriber seul]
security_notes: aucun
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: installe un logger global : conflit si tracing-log est réactivé (voir P0.3)
our_use: journalisation de l'application (fichiers de log, console)
decision: retenu
---
# tauri-plugin-log

Journalisation de l'application (fichiers de log, console).

- Déclarée par : `cartouche`.
- Version résolue : 2.10.1 ; dernière version stable publiée : 2.10.2 (2026-11-10).
- Utilisée dans : `src-tauri/src/app.rs`.
