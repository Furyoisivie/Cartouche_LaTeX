---
name: trash
kind: crate
version_pinned: 5.3.0
license: MIT
upstream: https://github.com/ArturKovacs/trash
repo: https://github.com/ArturKovacs/trash
maintained: true
last_release_at: 2026-11-17
alternatives: [suppression définitive]
security_notes: aucun
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: comportement dépendant de l'OS (corbeille absente sur certains Linux)
our_use: suppression réversible des fichiers via la corbeille
decision: retenu
---
# trash

Suppression réversible des fichiers via la corbeille.

- Déclarée par : `cartouche`.
- Version résolue : 5.3.0 ; dernière version stable publiée : 5.4.0 (2026-11-17).
- Utilisée dans : `src-tauri/src/files/mod.rs`.
