---
name: globset
kind: crate
version_pinned: 0.4.21
license: Unlicense OR MIT
upstream: https://github.com/BurntSushi/ripgrep/tree/master/crates/globset
repo: https://github.com/BurntSushi/ripgrep/tree/master/crates/globset
maintained: true
last_release_at: 2026-11-22
alternatives: [glob, wildmatch]
security_notes: aucun
performance_notes: compile plusieurs motifs en un seul automate
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible, même mainteneur que ripgrep
our_use: motifs d'exclusion du projet, de la recherche et du schéma de réglages
decision: retenu
---
# globset

Motifs d'exclusion du projet, de la recherche et du schéma de réglages.

- Déclarée par : `cartouche`.
- Version résolue : 0.4.21 ; dernière version stable publiée : 0.4.22 (2026-11-22).
- Utilisée dans : `src-tauri/src/project/mod.rs`, `src-tauri/src/search/mod.rs`, `src-tauri/src/settings/schema.rs`.
