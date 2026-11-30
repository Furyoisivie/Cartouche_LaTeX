---
name: futures-util
kind: crate
version_pinned: 0.3.34
license: MIT OR Apache-2.0
upstream: https://rust-lang.github.io/futures-rs
repo: https://github.com/rust-lang/futures-rs
maintained: true
last_release_at: 2026-08-11
alternatives: [futures-lite, tokio-stream]
security_notes: aucun
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible
our_use: consommation des flux HTTP en streaming (Ollama, fournisseurs, téléchargement Tectonic)
decision: retenu
---
# futures-util

Consommation des flux HTTP en streaming (Ollama, fournisseurs, téléchargement Tectonic).

- Déclarée par : `cartouche`.
- Version résolue : 0.3.34 ; dernière version stable publiée : 0.3.34 (2026-08-11).
- Utilisée dans : `src-tauri/src/ollama/client.rs`, `src-tauri/src/provider/mod.rs`, `src-tauri/src/tex_detect/tectonic_dl.rs`.
