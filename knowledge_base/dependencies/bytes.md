---
name: bytes
kind: crate
version_pinned: 1.12.1
license: MIT
upstream: https://github.com/tokio-rs/bytes
repo: https://github.com/tokio-rs/bytes
maintained: true
last_release_at: 2026-11-17
alternatives: []
security_notes: aucun
performance_notes: zéro-copie, Bytes clonable en O(1)
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible, crate socle de tokio
our_use: tampons des PDF servis par le protocole cartouche:// (cache PDF)
decision: retenu
---
# bytes

Tampons des PDF servis par le protocole cartouche:// (cache PDF).

- Déclarée par : `cartouche`.
- Version résolue : 1.12.1 ; dernière version stable publiée : 1.12.2 (2026-11-17).
- Utilisée dans : `src-tauri/src/compile/pdf_cache.rs`.
