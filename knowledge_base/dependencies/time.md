---
name: time
kind: crate
version_pinned: 0.3.55
license: MIT OR Apache-2.0
upstream: https://time-rs.github.io
repo: https://github.com/time-rs/time
maintained: true
last_release_at: 2026-08-01
alternatives: [chrono, jiff]
security_notes: aucun
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible
our_use: horodatage ISO 8601 des traces d'audit (.audit/<horodatage>/)
decision: retenu
---
# time

Horodatage ISO 8601 des traces d'audit (.audit/<horodatage>/).

- Déclarée par : `cartouche-audit`.
- Version résolue : 0.3.55 ; dernière version stable publiée : 0.3.55 (2026-08-01).
- Utilisée dans : `audit/src/runner.rs`, `audit/src/trace.rs`.
