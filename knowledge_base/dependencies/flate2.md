---
name: flate2
kind: crate
version_pinned: 1.1.11
license: MIT OR Apache-2.0
upstream: https://github.com/rust-lang/flate2-rs
repo: https://github.com/rust-lang/flate2-rs
maintained: true
last_release_at: 2026-11-06
alternatives: [miniz_oxide en direct, zlib-rs]
security_notes: aucun
performance_notes: backend rust_backend (miniz_oxide), pas de C
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible
our_use: décompression des .synctex.gz (crate synctex) et fichiers compressés
decision: retenu
---
# flate2

Décompression des .synctex.gz (crate synctex) et fichiers compressés.

- Déclarée par : `cartouche`, `synctex`.
- Version résolue : 1.1.11 ; dernière version stable publiée : 1.1.11 (2026-11-06).
- Utilisée dans : `crates/synctex/src/reader.rs`.
