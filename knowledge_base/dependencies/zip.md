---
name: zip
kind: crate
version_pinned: 9.4.2
license: MIT
upstream: https://github.com/zip-rs/zip2
repo: https://github.com/zip-rs/zip2
maintained: true
last_release_at: 2026-11-28
alternatives: [rc-zip, async_zip]
security_notes: lecture d'une archive téléchargée : SHA-256 vérifié avant extraction, une seule entrée lue en mémoire (pas de zip-slip)
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: historique de transferts de maintenance (zip → zip2)
our_use: extraction de l'exécutable Tectonic téléchargé
decision: retenu
---
# zip

Extraction de l'exécutable Tectonic téléchargé.

- Déclarée par : `cartouche`.
- Version résolue : 9.4.2 ; dernière version stable publiée : 9.9.0 (2026-11-28).
- Utilisée dans : `src-tauri/src/tex_detect/tectonic_dl.rs`.
