---
name: reqwest
kind: crate
version_pinned: 0.13.5
license: MIT OR Apache-2.0
upstream: https://github.com/seanmonstar/reqwest
repo: https://github.com/seanmonstar/reqwest
maintained: true
last_release_at: 2026-09-08
alternatives: [ureq, hyper direct]
security_notes: aucun ; TLS via rustls uniquement (pas d'OpenSSL)
performance_notes: client asynchrone mutualisé
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: graphe transitif large (hyper, h2, rustls)
our_use: HTTP vers Ollama, OpenAI, Anthropic et téléchargement de Tectonic
decision: retenu
---
# reqwest

HTTP vers Ollama, OpenAI, Anthropic et téléchargement de Tectonic.

- Déclarée par : `cartouche`.
- Version résolue : 0.13.5 ; dernière version stable publiée : 0.13.5 (2026-09-08).
- Utilisée dans : `src-tauri/src/ollama/client.rs`, `src-tauri/src/ollama/mod.rs`, `src-tauri/src/provider/anthropic.rs`, `src-tauri/src/provider/manager.rs`, `src-tauri/src/provider/mod.rs`, `src-tauri/src/provider/openai.rs`, `src-tauri/src/state.rs`, `src-tauri/src/tex_detect/tectonic_dl.rs`.
