// SPDX-License-Identifier: GPL-3.0-or-later
//! Contrat IPC (section 3.4) : types, erreur, événements, 74 commandes.

pub mod commands;
pub mod error;
pub mod events;
pub mod examples;
pub mod types;

/// Une seule liste source : elle produit `COMMANDS` et le `generate_handler!`.
macro_rules! with_commands {
    ($m:ident) => {
        $m! {
            app::app_bootstrap,
            app::app_metrics_report,
            app::app_metrics_get,
            app::app_notify_action,
            app::sys_keyboard_layout,
            app::sys_hardware,
            env::env_detect,
            env::tectonic_download,
            env::tectonic_download_cancel,
            env::tex_miktex_set_autoinstall,
            settings::settings_get,
            settings::settings_set,
            settings::keybindings_get,
            settings::keybindings_set,
            settings::keybindings_import,
            settings::keybindings_export,
            settings::workspace_get,
            settings::workspace_set,
            project::project_open,
            project::project_close,
            project::project_recent_list,
            project::project_recent_remove,
            project::project_set_trust,
            project::project_set_root,
            project::project_set_active_file,
            project::project_list_files,
            project::project_get_outline,
            project::editor_state_report,
            search::search_start,
            search::search_cancel,
            search::search_replace,
            fs::fs_read_file,
            fs::fs_write_file,
            fs::fs_create,
            fs::fs_rename,
            fs::fs_delete,
            compile::compile_start,
            compile::compile_cancel,
            compile::compile_status,
            compile::compile_recipes,
            compile::compile_log_read,
            compile::pdf_open_existing,
            synctex::synctex_forward,
            synctex::synctex_inverse,
            synctex::synctex_status,
            pty::pty_profiles,
            pty::pty_spawn,
            pty::pty_write,
            pty::pty_resize,
            pty::pty_kill,
            pty::pty_list,
            pty::pty_attach,
            pty::pty_foreground,
            ollama::ollama_status,
            ollama::ollama_start_server,
            ollama::ollama_list_models,
            ollama::ollama_pull,
            ollama::ollama_pull_cancel,
            ollama::ai_chat_start,
            ollama::ai_chat_cancel,
            chat::chat_list,
            chat::chat_create,
            chat::chat_load,
            chat::chat_append,
            compile::pdf_open_external,
            provider::provider_list,
            provider::provider_upsert,
            provider::provider_remove,
            provider::provider_set_key,
            provider::provider_models,
            kb::kb_search,
            kb::kb_ingest_folder,
            kb::kb_stats,
            kb::kb_embed_pending,
        }
    };
}

macro_rules! names {
    ($($m:ident :: $f:ident),* $(,)?) => {
        &[$(stringify!($f)),*]
    };
}

/// Les 74 commandes, dans l'ordre de la table 3.4.3 étendue (Palier 2).
pub const COMMANDS: &[&str] = with_commands!(names);

macro_rules! handler {
    ($($m:ident :: $f:ident),* $(,)?) => {
        tauri::generate_handler![$(commands::$m::$f),*]
    };
}

/// Gestionnaire Tauri des 74 commandes.
pub fn handler() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    with_commands!(handler)
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts() {
        assert_eq!(super::COMMANDS.len(), 74);
        assert_eq!(super::events::ALL.len(), 21);
        let mut s = super::COMMANDS.to_vec();
        s.sort();
        s.dedup();
        assert_eq!(s.len(), 74);
    }
}
