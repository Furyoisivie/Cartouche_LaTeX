---
name: encoding_rs
kind: crate
version_pinned: 0.8.44
license: (Apache-2.0 OR MIT) AND BSD-3-Clause
upstream: https://docs.rs/encoding_rs/
repo: https://github.com/hsivonen/encoding_rs
maintained: true
last_release_at: 2026-10-30
alternatives: [encoding (abandonnée), iconv]
security_notes: aucun
performance_notes: décodage SIMD rapide
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: licence composée avec BSD-3-Clause (données WHATWG), compatible
our_use: décodage Windows-1252 / ISO-8859-1 des .tex hérités
decision: retenu
---
# encoding_rs

Décodage Windows-1252 / ISO-8859-1 des .tex hérités.

- Déclarée par : `cartouche`.
- Version résolue : 0.8.44 ; dernière version stable publiée : 0.8.44 (2026-10-30).
- Utilisée dans : `src-tauri/src/files/textfile.rs`.
