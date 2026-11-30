---
name: clap
kind: crate
version_pinned: 4.6.7
license: MIT OR Apache-2.0
upstream: https://github.com/clap-rs/clap
repo: https://github.com/clap-rs/clap
maintained: true
last_release_at: 2026-11-24
alternatives: [argh, lexopt, pico-args]
security_notes: aucun
performance_notes: coût de compilation notable (derive), sans effet à l'exécution
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible
our_use: CLI du binaire cartouche-audit (--level, --only, --kb, --llm-host)
decision: retenu
---
# clap

CLI du binaire cartouche-audit (--level, --only, --kb, --llm-host).

- Déclarée par : `cartouche-audit`.
- Version résolue : 4.6.7 ; dernière version stable publiée : 4.6.10 (2026-11-24).
- Utilisée dans : `audit/src/main.rs`.
