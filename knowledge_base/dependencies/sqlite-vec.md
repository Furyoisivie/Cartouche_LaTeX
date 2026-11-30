---
name: sqlite-vec
kind: crate
version_pinned: 0.1.9
license: MIT/Apache-2.0
upstream: https://github.com/asg017/sqlite-vec
repo: https://github.com/asg017/sqlite-vec
maintained: true
last_release_at: 2026-03-31
alternatives: [sqlite-vss, lancedb, recherche cosinus maison]
security_notes: aucun ; code C compilé via cc
performance_notes: recherche vectorielle exacte (brute force), suffisante jusqu'à quelques dizaines de milliers de documents
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: pré-1.0, mainteneur unique, extension C
our_use: index vectoriel vec0 de la base de connaissances (embeddings nomic-embed-text)
decision: retenu
---
# sqlite-vec

Index vectoriel vec0 de la base de connaissances (embeddings nomic-embed-text).

- Déclarée par : `kb`.
- Version résolue : 0.1.9 ; dernière version stable publiée : 0.1.9 (2026-03-31).
- Utilisée dans : `crates/kb/src/lib.rs`.
