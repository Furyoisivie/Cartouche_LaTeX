---
name: zerocopy
kind: crate
version_pinned: 0.8.63
license: BSD-2-Clause OR Apache-2.0 OR MIT
upstream: https://github.com/google/zerocopy
repo: https://github.com/google/zerocopy
maintained: true
last_release_at: 2026-11-25
alternatives: [bytemuck]
security_notes: aucun ; évite le code unsafe de transmutation
performance_notes: zéro coût
licensing_fit: compatible GPL-3.0-or-later (licence permissive, autorisée par deny.toml)
risks: faible, maintenu par Google
our_use: conversion &[f32] → &[u8] des vecteurs stockés dans sqlite-vec
decision: retenu
---
# zerocopy

Conversion &[f32] → &[u8] des vecteurs stockés dans sqlite-vec.

- Déclarée par : `kb`.
- Version résolue : 0.8.63 ; dernière version stable publiée : 0.8.66 (2026-11-25).
- Utilisée dans : `crates/kb/src/lib.rs`.
