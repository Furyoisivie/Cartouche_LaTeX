// SPDX-License-Identifier: GPL-3.0-or-later
//! Réglages utilisateur et projet, raccourcis, chemins de configuration.

pub mod keybindings;
pub mod schema;
pub mod store;

use std::path::PathBuf;

pub const APP_ID: &str = "fr.cartouche.app";

/// Dossiers de l'application (3.6). `CARTOUCHE_CONFIG_DIR` remplace tout (E2E).
#[derive(Debug, Clone)]
pub struct AppDirs {
    /// `%APPDATA%\fr.cartouche.app` : settings.json, keybindings.json, trust.json, chats globales.
    pub config: PathBuf,
    /// `%LOCALAPPDATA%\fr.cartouche.app` : recent.json, env-cache.json, outils, caches.
    pub data: PathBuf,
    pub logs: PathBuf,
}

impl AppDirs {
    pub fn detect() -> Self {
        if let Ok(d) = std::env::var("CARTOUCHE_CONFIG_DIR")
            && !d.is_empty()
        {
            let base = PathBuf::from(d);
            return Self::under(base);
        }
        let config = dirs::config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join(APP_ID);
        let data = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join(APP_ID);
        let logs = data.join("logs");
        Self { config, data, logs }
    }

    /// Tous les dossiers sous `base` (tests, E2E).
    pub fn under(base: PathBuf) -> Self {
        Self {
            config: base.join("config"),
            data: base.join("data"),
            logs: base.join("data").join("logs"),
        }
    }

    pub fn settings(&self) -> PathBuf {
        self.config.join("settings.json")
    }
    pub fn keybindings(&self) -> PathBuf {
        self.config.join("keybindings.json")
    }
    pub fn trust(&self) -> PathBuf {
        self.config.join("trust.json")
    }
    pub fn recent(&self) -> PathBuf {
        self.data.join("recent.json")
    }
    pub fn env_cache(&self) -> PathBuf {
        self.data.join("env-cache.json")
    }
    pub fn tools(&self) -> PathBuf {
        self.data.join("tools")
    }
    pub fn global_chats(&self) -> PathBuf {
        self.config.join("chats")
    }
    pub fn model_cache(&self) -> PathBuf {
        self.data.join("ollama-show-cache.json")
    }
    /// Chemin de la base de connaissances SQLite (Palier 2).
    pub fn knowledge_db(&self) -> PathBuf {
        self.data.join("knowledge").join("cartouche.sqlite")
    }
    pub fn ensure(&self) {
        let _ = std::fs::create_dir_all(&self.config);
        let _ = std::fs::create_dir_all(&self.data);
        let _ = std::fs::create_dir_all(&self.logs);
    }
}
