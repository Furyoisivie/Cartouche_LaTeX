---
name: notify-debouncer-full
kind: crate
version_pinned: 0.7.0
license: MIT OR Apache-2.0
upstream: https://github.com/notify-rs/notify
repo: https://github.com/notify-rs/notify
maintained: true
last_release_at: 2026-11-21
alternatives: [notify-debouncer-mini, debounce maison]
security_notes: aucun
performance_notes: regroupe les rafales d'événements, suit les renommages
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible, même dépôt que notify
our_use: anti-rebond du watcher de fichiers
decision: retenu
---
# notify-debouncer-full

Anti-rebond du watcher de fichiers.

- Déclarée par : `cartouche`.
- Version résolue : 0.7.0 ; dernière version stable publiée : 0.8.0 (2026-11-21).
- Utilisée dans : `src-tauri/src/fs_watch/mod.rs`.
