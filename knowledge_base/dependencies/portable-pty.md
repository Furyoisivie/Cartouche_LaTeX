---
name: portable-pty
kind: crate
version_pinned: 0.9.0
license: MIT
upstream: https://github.com/wezterm/wezterm
repo: https://github.com/wezterm/wezterm
maintained: true
last_release_at: 2025-02-11
alternatives: [conpty direct, pty-process]
security_notes: aucun
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: publié depuis le monorepo wezterm, rythme de release irrégulier
our_use: terminal intégré (ConPTY sous Windows, pty Unix)
decision: retenu
---
# portable-pty

Terminal intégré (ConPTY sous Windows, pty Unix).

- Déclarée par : `cartouche`.
- Version résolue : 0.9.0 ; dernière version stable publiée : 0.9.0 (2025-02-11).
- Utilisée dans : `src-tauri/src/pty/service.rs`.
