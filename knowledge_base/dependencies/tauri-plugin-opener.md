---
name: tauri-plugin-opener
kind: crate
version_pinned: 2.7.2
license: Apache-2.0 OR MIT
upstream: https://github.com/tauri-apps/plugins-workspace
repo: https://github.com/tauri-apps/plugins-workspace
maintained: true
last_release_at: 2026-11-10
alternatives: [open, opener]
security_notes: ouverture d'URL et de fichiers externes : n'ouvrir que des cibles validées
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: version figée (=), suit tauri
our_use: ouverture du PDF et des liens dans les applications externes
decision: retenu
---
# tauri-plugin-opener

Ouverture du PDF et des liens dans les applications externes.

- Déclarée par : `cartouche`.
- Version résolue : 2.7.2 ; dernière version stable publiée : 2.7.3 (2026-11-10).
- Utilisée dans : `src-tauri/src/app.rs`, `src-tauri/src/ipc/commands/compile.rs`.
