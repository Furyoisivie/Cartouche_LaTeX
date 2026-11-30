---
name: memchr
kind: crate
version_pinned: 2.8.3
license: Unlicense OR MIT
upstream: https://github.com/BurntSushi/memchr
repo: https://github.com/BurntSushi/memchr
maintained: true
last_release_at: 2026-07-08
alternatives: [std::str::find]
security_notes: aucun
performance_notes: recherche d'octets SIMD
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible
our_use: découpe rapide des lignes du .log TeX (texlog::filestack)
decision: retenu
---
# memchr

Découpe rapide des lignes du .log TeX (texlog::filestack).

- Déclarée par : `texlog`.
- Version résolue : 2.8.3 ; dernière version stable publiée : 2.8.3 (2026-07-08).
- Utilisée dans : `crates/texlog/src/filestack.rs`.
