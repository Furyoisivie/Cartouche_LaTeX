---
name: xxhash-rust
kind: crate
version_pinned: 0.8.19
license: BSL-1.0
upstream: https://github.com/DoumanAsh/xxhash-rust
repo: https://github.com/DoumanAsh/xxhash-rust
maintained: true
last_release_at: 2026-11-15
alternatives: [twox-hash, blake3]
security_notes: aucun ; hachage non cryptographique
performance_notes: xxh3-64 très rapide
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: licence BSL-1.0, compatible
our_use: empreinte rapide des fichiers pour détecter les modifications
decision: retenu
---
# xxhash-rust

Empreinte rapide des fichiers pour détecter les modifications.

- Déclarée par : `cartouche`.
- Version résolue : 0.8.19 ; dernière version stable publiée : 0.8.21 (2026-11-15).
- Utilisée dans : `src-tauri/src/compile/direct.rs`, `src-tauri/src/files/textfile.rs`.
