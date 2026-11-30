---
name: windows
kind: crate
version_pinned: 0.62.2
license: MIT OR Apache-2.0
upstream: https://github.com/microsoft/windows-rs
repo: https://github.com/microsoft/windows-rs
maintained: true
last_release_at: 2026-11-30
alternatives: [windows-sys, winapi (abandonnée)]
security_notes: aucun ; appels unsafe à l'API Win32
performance_notes: compilation lourde, limitée aux features nécessaires
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: API générée, changements cassants fréquents entre versions
our_use: API Win32 : Job Objects, écriture atomique, énergie, clavier, DXGI
decision: retenu
---
# windows

API Win32 : Job Objects, écriture atomique, énergie, clavier, DXGI.

- Déclarée par : `cartouche`.
- Version résolue : 0.62.2 ; dernière version stable publiée : 0.101.0 (2026-11-30).
- Utilisée dans : `src-tauri/src/files/atomic.rs`, `src-tauri/src/proc/spawn.rs`, `src-tauri/src/pty/service.rs`, `src-tauri/src/sys/hardware.rs`, `src-tauri/src/sys/keyboard.rs`, `src-tauri/src/sys/power.rs`, `src-tauri/src/tex_detect/mod.rs`.
