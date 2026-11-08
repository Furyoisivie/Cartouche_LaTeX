// SPDX-License-Identifier: GPL-3.0-or-later
//! Noms des 21 événements (3.4.6) et émetteur abstrait, pour que les services
//! soient testables sans Tauri.

use std::sync::Arc;

use parking_lot::Mutex;
use serde::Serialize;

pub const APP_NOTIFY: &str = "app://notify";
pub const APP_OPEN_REQUEST: &str = "app://open-request";
pub const POWER_CHANGED: &str = "power://changed";
pub const ENV_ITEM: &str = "env://item";
pub const TECTONIC_PROGRESS: &str = "tectonic://progress";
pub const SETTINGS_CHANGED: &str = "settings://changed";
pub const PROJECT_ROOT_CHANGED: &str = "project://root-changed";
pub const PROJECT_OUTLINE: &str = "project://outline";
pub const PROJECT_TRUST_CHANGED: &str = "project://trust-changed";
pub const FS_CHANGED: &str = "fs://changed";
pub const SEARCH_RESULTS: &str = "search://results";
pub const SEARCH_DONE: &str = "search://done";
pub const COMPILE_STARTED: &str = "compile://started";
pub const COMPILE_PROGRESS: &str = "compile://progress";
pub const COMPILE_OUTPUT: &str = "compile://output";
pub const COMPILE_FINISHED: &str = "compile://finished";
pub const COMPILE_PACKAGE_INSTALL: &str = "compile://package-install";
pub const PTY_EXIT: &str = "pty://exit";
pub const OLLAMA_STATUS: &str = "ollama://status";
pub const OLLAMA_PULL_PROGRESS: &str = "ollama://pull-progress";
pub const OLLAMA_PULL_DONE: &str = "ollama://pull-done";

/// Les 21 événements du contrat, dans l'ordre de la table 3.4.6.
pub const ALL: [&str; 21] = [
    APP_NOTIFY,
    APP_OPEN_REQUEST,
    POWER_CHANGED,
    ENV_ITEM,
    TECTONIC_PROGRESS,
    SETTINGS_CHANGED,
    PROJECT_ROOT_CHANGED,
    PROJECT_OUTLINE,
    PROJECT_TRUST_CHANGED,
    FS_CHANGED,
    SEARCH_RESULTS,
    SEARCH_DONE,
    COMPILE_STARTED,
    COMPILE_PROGRESS,
    COMPILE_OUTPUT,
    COMPILE_FINISHED,
    COMPILE_PACKAGE_INSTALL,
    PTY_EXIT,
    OLLAMA_STATUS,
    OLLAMA_PULL_PROGRESS,
    OLLAMA_PULL_DONE,
];

/// Destination des événements globaux.
pub trait EventSink: Send + Sync + 'static {
    fn emit_value(&self, event: &'static str, payload: serde_json::Value);
}

/// Émetteur partagé par les services.
#[derive(Clone)]
pub struct Emitter(pub Arc<dyn EventSink>);

impl Emitter {
    pub fn emit<T: Serialize>(&self, event: &'static str, payload: &T) {
        debug_assert!(ALL.contains(&event), "événement hors contrat : {event}");
        match serde_json::to_value(payload) {
            Ok(v) => self.0.emit_value(event, v),
            Err(e) => tracing::error!("sérialisation de {event} impossible : {e}"),
        }
    }
    /// Émetteur qui ne fait rien.
    pub fn null() -> Self {
        Emitter(Arc::new(NullSink))
    }
}

struct NullSink;
impl EventSink for NullSink {
    fn emit_value(&self, _event: &'static str, _payload: serde_json::Value) {}
}

/// Émetteur qui enregistre (tests).
#[derive(Default)]
pub struct RecordingSink {
    pub events: Mutex<Vec<(&'static str, serde_json::Value)>>,
}

impl RecordingSink {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    pub fn of(&self, name: &str) -> Vec<serde_json::Value> {
        self.events
            .lock()
            .iter()
            .filter(|(n, _)| *n == name)
            .map(|(_, v)| v.clone())
            .collect()
    }
    pub fn clear(&self) {
        self.events.lock().clear();
    }
}

impl EventSink for RecordingSink {
    fn emit_value(&self, event: &'static str, payload: serde_json::Value) {
        self.events.lock().push((event, payload));
    }
}

/// Émission vers le webview via Tauri.
pub struct TauriSink<R: tauri::Runtime>(pub tauri::AppHandle<R>);

impl<R: tauri::Runtime> EventSink for TauriSink<R> {
    fn emit_value(&self, event: &'static str, payload: serde_json::Value) {
        use tauri::Emitter as _;
        if let Err(e) = self.0.emit(event, payload) {
            tracing::warn!("émission de {event} impossible : {e}");
        }
    }
}

/// Limiteur de débit simple : au plus `per_sec` émissions par seconde et par clé.
pub struct Throttle {
    min_interval: std::time::Duration,
    last: Mutex<std::collections::HashMap<String, std::time::Instant>>,
}

impl Throttle {
    pub fn per_second(per_sec: u32) -> Self {
        Self {
            min_interval: std::time::Duration::from_millis(1000 / per_sec.max(1) as u64),
            last: Mutex::new(Default::default()),
        }
    }
    /// Vrai si l'émission est autorisée maintenant pour `key`.
    pub fn allow(&self, key: &str) -> bool {
        let now = std::time::Instant::now();
        let mut m = self.last.lock();
        match m.get(key) {
            Some(t) if now.duration_since(*t) < self.min_interval => false,
            _ => {
                m.insert(key.to_string(), now);
                true
            }
        }
    }
}
