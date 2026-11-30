---
name: chardetng
kind: crate
version_pinned: 1.0.0
license: Apache-2.0 OR MIT
upstream: https://docs.rs/chardetng/
repo: https://github.com/hsivonen/chardetng
maintained: true
last_release_at: 2026-03-30
alternatives: [charset-normalizer-rs, détection maison]
security_notes: aucun
performance_notes: heuristique en une passe, appelée seulement si l'UTF-8 strict échoue
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: maintenance lente (crate stable, peu de releases)
our_use: détection d'encodage des .tex hérités non UTF-8
decision: retenu
---
# chardetng

Détection d'encodage des .tex hérités non UTF-8.

- Déclarée par : `cartouche`.
- Version résolue : 1.0.0 ; dernière version stable publiée : 1.0.0 (2026-03-30).
- Utilisée dans : `src-tauri/src/files/textfile.rs`.
