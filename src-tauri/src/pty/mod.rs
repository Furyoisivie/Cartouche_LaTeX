// SPDX-License-Identifier: GPL-3.0-or-later
//! Terminal intégré : profils, sessions ConPTY, processus actif.

pub mod foreground;
pub mod profiles;
pub mod service;

pub use service::{PtyOutput, PtyService, SpawnParams};
