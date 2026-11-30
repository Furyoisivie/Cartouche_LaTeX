---
name: regex
kind: crate
version_pinned: 1.13.1
license: MIT OR Apache-2.0
upstream: https://github.com/rust-lang/regex
repo: https://github.com/rust-lang/regex
maintained: true
last_release_at: 2026-11-18
alternatives: [fancy-regex, aho-corasick]
security_notes: aucun ; temps linéaire garanti (pas de ReDoS)
performance_notes: automates compilés une fois (OnceLock)
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible
our_use: analyse des logs TeX, recherche, raccourcis clavier, détection TeX
decision: retenu
---
# regex

Analyse des logs TeX, recherche, raccourcis clavier, détection TeX.

- Déclarée par : `cartouche`, `texlog`, `texmeta`.
- Version résolue : 1.13.1 ; dernière version stable publiée : 1.13.2 (2026-11-18).
- Utilisée dans : `src-tauri/src/compile/runner.rs`, `src-tauri/src/search/mod.rs`, `src-tauri/src/settings/keybindings.rs`, `src-tauri/src/settings/schema.rs`, `src-tauri/src/tex_detect/mod.rs`, `crates/texlog/src/bib.rs`, `crates/texlog/src/rules.rs`.
