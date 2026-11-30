---
name: notify
kind: crate
version_pinned: 8.2.2
license: CC0-1.0
upstream: https://github.com/notify-rs/notify
repo: https://github.com/notify-rs/notify
maintained: true
last_release_at: 2026-11-21
alternatives: [polling maison, watchexec]
security_notes: aucun
performance_notes: événements natifs (ReadDirectoryChangesW sous Windows)
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: licence CC0-1.0 (domaine public), compatible
our_use: surveillance des fichiers du projet ouvert
decision: retenu
---
# notify

Surveillance des fichiers du projet ouvert.

- Déclarée par : `cartouche`.
- Version résolue : 8.2.2 ; dernière version stable publiée : 9.0.0 (2026-11-21).
- Utilisée dans : `src-tauri/src/fs_watch/mod.rs`.
