---
name: parking_lot
kind: crate
version_pinned: 0.13.0
license: MIT OR Apache-2.0
upstream: https://github.com/Amanieu/parking_lot
repo: https://github.com/Amanieu/parking_lot
maintained: true
last_release_at: 2026-10-21
alternatives: [std::sync::Mutex]
security_notes: aucun
performance_notes: verrous plus compacts et rapides que std
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: doublon 0.12/0.13 dans le graphe (transitif via tokio/hyper), non réparable depuis le workspace
our_use: verrous des services (compilation, cache PDF, chat_store, auto-écritures)
decision: retenu
---
# parking_lot

Verrous des services (compilation, cache PDF, chat_store, auto-écritures).

- Déclarée par : `cartouche`.
- Version résolue : 0.13.0 ; dernière version stable publiée : 0.13.0 (2026-10-21).
- Utilisée dans : `src-tauri/src/chat_store/mod.rs`, `src-tauri/src/compile/pdf_cache.rs`, `src-tauri/src/compile/runner.rs`, `src-tauri/src/compile/service.rs`, `src-tauri/src/files/selfwrites.rs`, `src-tauri/src/fs_watch/mod.rs`, `src-tauri/src/ipc/commands/pty.rs`, `src-tauri/src/ipc/events.rs`, ….
