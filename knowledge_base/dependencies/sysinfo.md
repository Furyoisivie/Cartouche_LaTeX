---
name: sysinfo
kind: crate
version_pinned: 0.39.6
license: MIT
upstream: https://github.com/GuillaumeGomez/sysinfo
repo: https://github.com/GuillaumeGomez/sysinfo
maintained: true
last_release_at: 2026-11-30
alternatives: [appels OS directs]
security_notes: aucun
performance_notes: feature system seule pour limiter le coût
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: API qui change souvent entre versions mineures
our_use: métriques CPU/RAM, matériel, arbre de processus du terminal
decision: retenu
---
# sysinfo

Métriques CPU/RAM, matériel, arbre de processus du terminal.

- Déclarée par : `cartouche`.
- Version résolue : 0.39.6 ; dernière version stable publiée : 0.40.5 (2026-11-30).
- Utilisée dans : `src-tauri/src/metrics.rs`, `src-tauri/src/pty/foreground.rs`, `src-tauri/src/sys/hardware.rs`.
