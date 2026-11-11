// SPDX-License-Identifier: GPL-3.0-or-later
//! Les 70 commandes (3.4.3), fonctions minces qui délèguent aux services.

pub mod app;
pub mod chat;
pub mod compile;
pub mod env;
pub mod fs;
pub mod ollama;
pub mod project;
pub mod provider;
pub mod pty;
pub mod search;
pub mod settings;
pub mod synctex;

pub type St<'a> = tauri::State<'a, crate::state::AppState>;
