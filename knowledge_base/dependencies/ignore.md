---
name: ignore
kind: crate
version_pinned: 0.4.34
license: Unlicense OR MIT
upstream: https://github.com/BurntSushi/ripgrep/tree/master/crates/ignore
repo: https://github.com/BurntSushi/ripgrep/tree/master/crates/ignore
maintained: true
last_release_at: 2026-11-22
alternatives: [walkdir + globset à la main]
security_notes: aucun
performance_notes: parcours parallèle respectant .gitignore
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible
our_use: parcours du projet (arbre, recherche, watcher) en respectant .gitignore
decision: retenu
---
# ignore

Parcours du projet (arbre, recherche, watcher) en respectant .gitignore.

- Déclarée par : `cartouche`.
- Version résolue : 0.4.34 ; dernière version stable publiée : 0.4.35 (2026-11-22).
- Utilisée dans : `src-tauri/src/fs_watch/mod.rs`, `src-tauri/src/project/mod.rs`, `src-tauri/src/search/mod.rs`.
