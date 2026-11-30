// SPDX-License-Identifier: GPL-3.0-or-later
//! Agents concrets : `echo` (démonstration, tranche A), `security`
//! (cargo deny, tranche B), `quality` (fmt, clippy, tests, tranche C),
//! `dependencies` (cargo metadata + fiches kb, tranche D), `performance`
//! (cargo bench + comparaison au run précédent, tranche E).

pub mod dependencies;
pub mod echo;
pub mod performance;
pub mod quality;
pub mod security;
