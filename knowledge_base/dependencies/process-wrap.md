---
name: process-wrap
kind: crate
version_pinned: 10.0.1
license: Apache-2.0 OR MIT
upstream: https://github.com/watchexec/process-wrap
repo: https://github.com/watchexec/process-wrap
maintained: true
last_release_at: 2026-11-24
alternatives: [command-group, gestion Job Object maison]
security_notes: aucun
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible ; API qui évolue entre versions majeures
our_use: lancement des compilations TeX dans un Job Object / groupe de processus, kill-on-drop
decision: retenu
---
# process-wrap

Lancement des compilations TeX dans un Job Object / groupe de processus, kill-on-drop.

- Déclarée par : `cartouche`.
- Version résolue : 10.0.1 ; dernière version stable publiée : 11.0.0 (2026-11-24).
- Utilisée dans : `src-tauri/src/proc/spawn.rs`.
