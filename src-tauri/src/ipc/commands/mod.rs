// SPDX-License-Identifier: GPL-3.0-or-later
//! Les 73 commandes (70 initiales + 3 pour la base de connaissances, Palier 2).

pub mod app;
pub mod chat;
pub mod compile;
pub mod env;
pub mod fs;
pub mod kb;
pub mod ollama;
pub mod project;
pub mod provider;
pub mod pty;
pub mod search;
pub mod settings;
pub mod synctex;

pub type St<'a> = tauri::State<'a, crate::state::AppState>;
