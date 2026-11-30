---
name: uuid
kind: crate
version_pinned: 1.29.1
license: Apache-2.0 OR MIT
upstream: https://github.com/uuid-rs/uuid
repo: https://github.com/uuid-rs/uuid
maintained: true
last_release_at: 2026-11-17
alternatives: [ulid, compteur maison]
security_notes: aucun
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible
our_use: identifiants de conversations, jobs de compilation, notifications
decision: retenu
---
# uuid

Identifiants de conversations, jobs de compilation, notifications.

- Déclarée par : `cartouche`.
- Version résolue : 1.29.1 ; dernière version stable publiée : 1.29.3 (2026-11-17).
- Utilisée dans : `src-tauri/src/chat_store/mod.rs`, `src-tauri/src/compile/pdf_cache.rs`, `src-tauri/src/compile/service.rs`, `src-tauri/src/ipc/commands/search.rs`, `src-tauri/src/notify_center.rs`, `src-tauri/src/ollama/mod.rs`, `src-tauri/src/provider/manager.rs`, `src-tauri/src/pty/service.rs`.
