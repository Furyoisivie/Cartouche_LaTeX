---
name: sha2
kind: crate
version_pinned: 0.10.9
license: MIT OR Apache-2.0
upstream: https://github.com/RustCrypto/hashes
repo: https://github.com/RustCrypto/hashes
maintained: true
last_release_at: 2026-11-30
alternatives: [ring, aws-lc-rs]
security_notes: aucun
performance_notes: implémentation pure Rust avec accélération matérielle
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: alignée sur 0.10 car imposée par tauri-codegen/wry ; ne pas passer en 0.11 seule
our_use: intégrité du téléchargement Tectonic, empreinte des documents de la base de connaissances
decision: retenu
---
# sha2

Intégrité du téléchargement Tectonic, empreinte des documents de la base de connaissances.

- Déclarée par : `cartouche`, `kb`.
- Version résolue : 0.10.9 ; dernière version stable publiée : 0.11.3 (2026-11-30).
- Utilisée dans : `src-tauri/src/tex_detect/tectonic_dl.rs`, `crates/kb/src/lib.rs`.
