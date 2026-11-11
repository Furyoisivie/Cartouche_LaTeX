// SPDX-License-Identifier: GPL-3.0-or-later
//! État de l'application : services partagés et projet courant.

use std::collections::BTreeMap;
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use crate::chat_store::ChatStore;
use crate::compile::pdf_cache::PdfCache;
use crate::compile::runner::{RealRunner, Runner};
use crate::compile::service::CompileService;
use crate::files::selfwrites::SelfWrites;
use crate::ipc::events::{Emitter, EventSink};
use crate::ipc::types::*;
use crate::kb::KbService;
use crate::metrics::Metrics;
use crate::notify_center::NotifyCenter;
use crate::ollama::OllamaService;
use crate::project::Project;
use crate::project::recent::Recents;
use crate::provider::ProviderManager;
use crate::pty::PtyService;
use crate::secrets::{KeyringStore, SecretStore};
use crate::settings::AppDirs;
use crate::settings::store::SettingsStore;
use crate::synctex_svc::SynctexService;

pub struct Core {
    pub rt: Handle,
    pub dirs: AppDirs,
    pub emitter: Emitter,
    pub settings: Mutex<SettingsStore>,
    pub keybindings: Mutex<KeybindingsFile>,
    pub recents: Mutex<Recents>,
    pub trust: Mutex<BTreeMap<String, TrustState>>,
    pub env: RwLock<Option<EnvReport>>,
    pub env_lock: tokio::sync::Mutex<()>,
    pub project: RwLock<Option<Arc<Project>>>,
    pub selfw: Arc<SelfWrites>,
    pub pdf: Arc<PdfCache>,
    pub compile: Arc<CompileService>,
    pub synctex: Arc<SynctexService>,
    pub pty: Arc<PtyService>,
    pub ollama: Arc<OllamaService>,
    pub providers: Arc<ProviderManager>,
    pub kb: Arc<KbService>,
    pub chats: ChatStore,
    pub metrics: Metrics,
    pub notify: NotifyCenter,
    pub tectonic_cancel: Mutex<Option<CancellationToken>>,
    pub open_request: Mutex<Vec<String>>,
    pub process_start_ms: i64,
    pub first_run: bool,
    pub hardware: HardwareInfo,
    pub http: reqwest::Client,
}

/// Options de construction (tests, E2E).
pub struct CoreOptions {
    pub dirs: AppDirs,
    pub sink: Arc<dyn EventSink>,
    pub runner: Arc<dyn Runner>,
    pub process_start_ms: i64,
    pub open_request: Vec<String>,
    /// Détection du matériel (désactivable en test pour la vitesse).
    pub hardware: Option<HardwareInfo>,
    /// Magasin des clés API (KeyringStore en production, MemoryStore dans les
    /// tests pour ne jamais toucher le trousseau de l'OS).
    pub secrets: Arc<dyn SecretStore>,
}

impl CoreOptions {
    pub fn new(dirs: AppDirs, sink: Arc<dyn EventSink>) -> Self {
        Self {
            dirs,
            sink,
            runner: Arc::new(RealRunner),
            process_start_ms: now_ms(),
            open_request: vec![],
            hardware: None,
            secrets: Arc::new(KeyringStore),
        }
    }
}

impl Core {
    pub fn new(rt: Handle, opts: CoreOptions) -> Arc<Self> {
        opts.dirs.ensure();
        let emitter = Emitter(opts.sink);
        let hardware = opts.hardware.unwrap_or_else(crate::sys::hardware::detect);
        let first_run = !opts.dirs.settings().exists();
        let (settings, invalid) =
            SettingsStore::new(opts.dirs.settings(), hardware.recommended_preset);
        let keybindings = crate::settings::keybindings::load(&opts.dirs.keybindings());
        let recents = Recents::load(&opts.dirs.recent());
        let trust = crate::project::trust::load(&opts.dirs.trust());
        let pdf = PdfCache::new();
        let compile = CompileService::new(rt.clone(), opts.runner, emitter.clone(), pdf.clone());
        let http = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap_or_default();
        let ollama = OllamaService::new(
            rt.clone(),
            emitter.clone(),
            http.clone(),
            opts.dirs.model_cache(),
        );
        let providers = ProviderManager::new(rt.clone(), http.clone(), opts.secrets.clone());
        // Base de connaissances : échec d'ouverture non bloquant (service
        // marqué absent via une base en mémoire pour ne pas planter l'app).
        // Palier 2 tranche E : on injecte Ollama pour les embeddings. Si le
        // service n'est pas prêt à la construction (pas d'host configuré, pas
        // de modèle d'embedding), KbService dégrade proprement (search hybrid
        // retombe sur FTS5).
        let kb = match KbService::open(&opts.dirs.knowledge_db(), Some(ollama.clone())) {
            Ok(k) => k,
            Err(e) => {
                tracing::warn!(
                    "Base de connaissances inaccessible, nouvelle tentative : {}",
                    e.message
                );
                KbService::open(&opts.dirs.knowledge_db(), Some(ollama.clone()))
                    .expect("ouverture base de connaissances")
            }
        };
        let core = Arc::new(Self {
            rt: rt.clone(),
            chats: ChatStore::new(opts.dirs.global_chats()),
            dirs: opts.dirs,
            notify: NotifyCenter::new(emitter.clone()),
            pty: PtyService::new(emitter.clone()),
            emitter,
            settings: Mutex::new(settings),
            keybindings: Mutex::new(keybindings),
            recents: Mutex::new(recents),
            trust: Mutex::new(trust),
            env: RwLock::new(None),
            env_lock: tokio::sync::Mutex::new(()),
            project: RwLock::new(None),
            selfw: Arc::new(SelfWrites::new()),
            pdf,
            compile,
            synctex: SynctexService::new(),
            ollama,
            providers,
            kb,
            metrics: Metrics::default(),
            tectonic_cancel: Mutex::new(None),
            open_request: Mutex::new(opts.open_request),
            process_start_ms: opts.process_start_ms,
            first_run,
            hardware,
            http,
        });
        core.compile
            .set_after_build(Some(Arc::new(crate::project::AfterBuildHook(
                Arc::downgrade(&core),
            ))));
        // Câble le cœur au gestionnaire de fournisseurs et charge `ai.providers`.
        core.providers.attach(&core);
        if let Some(p) = invalid {
            core.notify.warning(
                NotificationSource::App,
                "Le fichier de réglages était illisible : les valeurs par défaut sont utilisées.",
                Some(format!(
                    "Copie conservée : {}",
                    crate::files::paths::display_abs(&p)
                )),
            );
        }
        // Cache de détection de l'environnement.
        if let Ok(b) = std::fs::read(core.dirs.env_cache())
            && let Ok(c) = serde_json::from_slice::<crate::tex_detect::EnvCache>(&b)
        {
            *core.env.write() = Some(c.report);
        }
        core
    }

    pub fn project(&self) -> Option<Arc<Project>> {
        self.project.read().clone()
    }

    pub fn require_project(&self) -> Result<Arc<Project>, crate::ipc::error::IpcError> {
        self.project()
            .ok_or_else(crate::ipc::error::IpcError::no_project)
    }

    /// Distribution TeX connue (dernière détection), `none` sinon.
    pub fn tex(&self) -> TexDistribution {
        self.env
            .read()
            .as_ref()
            .map(|e| e.tex.clone())
            .unwrap_or_else(TexDistribution::none)
    }

    pub fn setting(&self, key: &str) -> serde_json::Value {
        self.settings
            .lock()
            .effective()
            .get(key)
            .cloned()
            .unwrap_or(serde_json::Value::Null)
    }
    pub fn setting_str(&self, key: &str) -> Option<String> {
        self.setting(key).as_str().map(str::to_string)
    }
    pub fn setting_bool(&self, key: &str) -> bool {
        self.setting(key).as_bool().unwrap_or(false)
    }
    pub fn setting_u64(&self, key: &str) -> u64 {
        self.setting(key).as_u64().unwrap_or(0)
    }

    /// Arrêt propre : tue les arbres de processus (compilation et terminaux).
    pub fn shutdown(&self) {
        self.compile.cancel();
        self.pty.kill_all();
        if let Some(t) = self.tectonic_cancel.lock().take() {
            t.cancel();
        }
        self.ollama.shutdown();
        self.providers.shutdown();
    }
}

/// État géré par Tauri.
#[derive(Clone)]
pub struct AppState(pub Arc<Core>);

impl std::ops::Deref for AppState {
    type Target = Core;
    fn deref(&self) -> &Core {
        &self.0
    }
}
