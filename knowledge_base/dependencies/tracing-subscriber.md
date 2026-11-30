---
name: tracing-subscriber
kind: crate
version_pinned: 0.3.23
license: MIT
upstream: https://tokio.rs
repo: https://github.com/tokio-rs/tracing
maintained: true
last_release_at: 2026-03-13
alternatives: [tracing-appender, logger maison]
security_notes: aucun
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: **default-features = false obligatoire** : la feature tracing-log fait paniquer le boot (P0.3)
our_use: abonné tracing (fmt, env-filter, json) de l'application et de l'audit
decision: retenu
---
# tracing-subscriber

Abonné tracing (fmt, env-filter, json) de l'application et de l'audit.

- Déclarée par : `cartouche`, `cartouche-audit`.
- Version résolue : 0.3.23 ; dernière version stable publiée : 0.3.23 (2026-03-13).
- Utilisée dans : `src-tauri/src/app.rs`, `audit/src/main.rs`.
