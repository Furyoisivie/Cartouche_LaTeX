// SPDX-License-Identifier: GPL-3.0-or-later
//! Agents concrets : `echo` (démonstration, tranche A), `security`
//! (cargo deny, tranche B), `quality` (fmt, clippy, tests, tranche C),
//! `dependencies` (cargo metadata + fiches kb, tranche D). La tranche E
//! ajoutera l'agent performance.

pub mod dependencies;
pub mod echo;
pub mod quality;
pub mod security;
