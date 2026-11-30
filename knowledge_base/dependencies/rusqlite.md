---
name: rusqlite
kind: crate
version_pinned: 0.42.0
license: MIT
upstream: https://github.com/rusqlite/rusqlite
repo: https://github.com/rusqlite/rusqlite
maintained: true
last_release_at: 2026-11-15
alternatives: [sqlx, libsql]
security_notes: RUSTSEC-2026-0459 (SQLite embarqué) corrigé par la montée en 0.42 ; suivre les avis SQLite car `bundled`
performance_notes: SQLite compilé en statique avec FTS5
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: SQLite embarqué : chaque CVE SQLite impose une montée de version
our_use: base de connaissances (crate kb) : FTS5, métadonnées, vecteurs
decision: retenu
---
# rusqlite

Base de connaissances (crate kb) : FTS5, métadonnées, vecteurs.

- Déclarée par : `kb`.
- Version résolue : 0.42.0 ; dernière version stable publiée : 0.43.0 (2026-11-15).
- Utilisée dans : `crates/kb/src/lib.rs`, `crates/kb/src/schema.rs`.
