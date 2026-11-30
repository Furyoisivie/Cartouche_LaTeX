---
name: keyring
kind: crate
version_pinned: 3.6.3
license: MIT OR Apache-2.0
upstream: https://github.com/open-source-cooperative/keyring-rs/wiki/Keyring
repo: https://github.com/hwchen/keyring-rs
maintained: true
last_release_at: 2026-08-29
alternatives: [stockage chiffré maison, secret-service direct]
security_notes: aucun ; protège les clés API
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: backends natifs seulement (pas de dbus) ; un changement de backend peut perdre les clés stockées
our_use: clés API OpenAI / Anthropic dans le trousseau OS (Credential Manager sous Windows)
decision: retenu
---
# keyring

Clés API OpenAI / Anthropic dans le trousseau OS (Credential Manager sous Windows).

- Déclarée par : `cartouche`.
- Version résolue : 3.6.3 ; dernière version stable publiée : 4.2.0 (2026-08-29).
- Utilisée dans : `src-tauri/src/secrets/mod.rs`.
