---
name: walkdir
kind: crate
version_pinned: 2.5.0
license: Unlicense/MIT
upstream: https://github.com/BurntSushi/walkdir
repo: https://github.com/BurntSushi/walkdir
maintained: true
last_release_at: 2026-11-21
alternatives: [ignore, std::fs::read_dir récursif]
security_notes: aucun
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible, crate figée et stable
our_use: parcours récursif des dossiers d'ingestion de la base de connaissances
decision: retenu
---
# walkdir

Parcours récursif des dossiers d'ingestion de la base de connaissances.

- Déclarée par : `kb`.
- Version résolue : 2.5.0 ; dernière version stable publiée : 2.5.1 (2026-11-21).
- Utilisée dans : `crates/kb/src/ingest.rs`.
