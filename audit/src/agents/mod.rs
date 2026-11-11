// SPDX-License-Identifier: GPL-3.0-or-later
//! Agents concrets : `echo` (démonstration, tranche A), `security`
//! (cargo deny, tranche B), `quality` (clippy + tests, tranche C). Les
//! tranches D et E ajoutent les agents dépendances et performance.

pub mod echo;
pub mod quality;
pub mod security;
