---
name: dunce
kind: crate
version_pinned: 1.0.5
license: CC0-1.0 OR MIT-0 OR Apache-2.0
upstream: https://lib.rs/crates/dunce
repo: https://gitlab.com/kornelski/dunce
maintained: false
last_release_at: 2024-08-04
alternatives: [std::fs::canonicalize + nettoyage manuel]
security_notes: aucun
performance_notes: négligeable
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible, crate minuscule et figée
our_use: canonicalisation Windows sans préfixe \\?\ (chemins de fichiers, watcher, diagnostics)
decision: retenu
---
# dunce

Canonicalisation Windows sans préfixe \\?\ (chemins de fichiers, watcher, diagnostics).

- Déclarée par : `cartouche`.
- Version résolue : 1.0.5 ; dernière version stable publiée : 1.0.5 (2024-08-04).
- Utilisée dans : `src-tauri/src/compile/diagnostics.rs`, `src-tauri/src/files/mod.rs`, `src-tauri/src/files/paths.rs`, `src-tauri/src/fs_watch/mod.rs`, `src-tauri/src/proc/resolve.rs`, `src-tauri/src/search/mod.rs`, `src-tauri/src/synctex_svc/mod.rs`.
