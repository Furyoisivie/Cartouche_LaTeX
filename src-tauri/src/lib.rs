// SPDX-License-Identifier: GPL-3.0-or-later
//! Cœur de Cartouche : services, commandes IPC et application Tauri.

pub mod chat_store;
pub mod compile;
pub mod ext;
pub mod files;
pub mod fs_watch;
pub mod ipc;
pub mod kb;
pub mod metrics;
pub mod notify_center;
pub mod ollama;
pub mod proc;
pub mod project;
pub mod provider;
pub mod pty;
pub mod search;
pub mod secrets;
pub mod settings;
pub mod state;
pub mod synctex_svc;
pub mod sys;
pub mod tex_detect;

pub mod app;

pub use app::run;
