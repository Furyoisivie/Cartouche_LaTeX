---
name: tauri
kind: crate
version_pinned: 2.12.5
license: Apache-2.0 OR MIT
upstream: https://tauri.app/
repo: https://github.com/tauri-apps/tauri
maintained: true
last_release_at: 2026-11-28
alternatives: [electron, wry direct]
security_notes: suivre les GHSA tauri ; surface IPC exposée au webview
performance_notes: binaire léger, WebView2 système
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: version figée (=) ; cœur de l'application, montée coordonnée avec les plugins
our_use: socle de l'application : fenêtres, IPC, protocole cartouche://
decision: retenu
---
# tauri

Socle de l'application : fenêtres, IPC, protocole cartouche://.

- Déclarée par : `cartouche`.
- Version résolue : 2.12.5 ; dernière version stable publiée : 2.13.0 (2026-11-28).
- Utilisée dans : `src-tauri/src/app.rs`, `src-tauri/src/compile/protocol.rs`, `src-tauri/src/ipc/commands/app.rs`, `src-tauri/src/ipc/commands/chat.rs`, `src-tauri/src/ipc/commands/compile.rs`, `src-tauri/src/ipc/commands/env.rs`, `src-tauri/src/ipc/commands/fs.rs`, `src-tauri/src/ipc/commands/kb.rs`, ….
