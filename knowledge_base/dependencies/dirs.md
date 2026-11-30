---
name: dirs
kind: crate
version_pinned: 7.0.0
license: MIT OR Apache-2.0
upstream: https://codeberg.org/dirs/dirs-rs
repo: https://codeberg.org/dirs/dirs-rs
maintained: true
last_release_at: 2026-09-05
alternatives: [directories, etcetera, home]
security_notes: aucun
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible ; changement d'hébergeur vers Codeberg à surveiller
our_use: dossiers utilisateur (config, données, home) pour réglages, PTY et détection TeX
decision: retenu
---
# dirs

Dossiers utilisateur (config, données, home) pour réglages, PTY et détection TeX.

- Déclarée par : `cartouche`.
- Version résolue : 7.0.0 ; dernière version stable publiée : 7.0.0 (2026-09-05).
- Utilisée dans : `src-tauri/src/ipc/commands/pty.rs`, `src-tauri/src/proc/resolve.rs`, `src-tauri/src/settings/mod.rs`, `src-tauri/src/tex_detect/unix.rs`.
