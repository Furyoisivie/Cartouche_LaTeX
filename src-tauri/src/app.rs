// SPDX-License-Identifier: GPL-3.0-or-later
//! Construction de l'application Tauri : plugins, état, protocole `cartouche`,
//! instance unique, accélérateurs WebView2, tâches de fond, arrêt propre.

use std::sync::Arc;

use tauri::{Manager, RunEvent};

use crate::ipc::events::{self, TauriSink};
use crate::ipc::types::*;
use crate::settings::AppDirs;
use crate::state::{AppState, Core, CoreOptions};

/// Chemins passés en ligne de commande (association `.tex`, deuxième instance).
pub fn paths_from_args(args: &[String], cwd: &std::path::Path) -> Vec<String> {
    args.iter()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .map(|a| {
            let p = std::path::Path::new(a);
            let abs = if p.is_absolute() {
                p.to_path_buf()
            } else {
                cwd.join(p)
            };
            crate::files::paths::display_abs(&abs)
        })
        .filter(|p| std::path::Path::new(p).exists())
        .collect()
}

fn prevent_default_plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    use tauri_plugin_prevent_default::Flags;
    let b = tauri_plugin_prevent_default::Builder::new().with_flags(Flags::debug());
    #[cfg(windows)]
    let b = {
        use tauri_plugin_prevent_default::PlatformOptions;
        b.platform(
            PlatformOptions::new()
                .browser_accelerator_keys(cfg!(debug_assertions))
                .general_autofill(false)
                .password_autosave(false)
                .default_context_menus(cfg!(debug_assertions)),
        )
    };
    b.build()
}

/// Collecteur `tracing` structure (observabilite, Palier 0). Additif : n'affecte
/// pas `tauri-plugin-log`, qui conserve la capture de `log` et la rotation de
/// fichiers. Filtrage par module via `CARTOUCHE_LOG` (defaut « info »), sortie
/// JSON si `CARTOUCHE_LOG_JSON` est defini. `try_init` reste sans effet si un
/// collecteur global existe deja (tests, deuxieme appel), donc jamais de panique.
fn init_tracing() {
    use tracing_subscriber::{fmt, prelude::*, EnvFilter};
    let filter =
        EnvFilter::try_from_env("CARTOUCHE_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    let registry = tracing_subscriber::registry().with(filter);
    if std::env::var_os("CARTOUCHE_LOG_JSON").is_some() {
        let _ = registry
            .with(fmt::layer().json().with_writer(std::io::stderr))
            .try_init();
    } else {
        let _ = registry
            .with(fmt::layer().with_writer(std::io::stderr))
            .try_init();
    }
}

pub fn run(process_start_ms: i64) {
    init_tracing();
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "mcp-stdio") {
        eprintln!("cartouche mcp-stdio : réservé à la v1.");
        std::process::exit(2);
    }
    let dump_metrics =
        cfg!(debug_assertions) && args.iter().any(|a| a == "--dump-metrics-and-exit");
    let cwd = std::env::current_dir().unwrap_or_default();
    let open_request = paths_from_args(&args, &cwd);
    let dirs = AppDirs::detect();
    dirs.ensure();

    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            let paths = paths_from_args(&argv, std::path::Path::new(&cwd));
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
            if !paths.is_empty() {
                use tauri::Emitter;
                let _ = app.emit(events::APP_OPEN_REQUEST, OpenRequestEvent { paths });
            }
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .targets([tauri_plugin_log::Target::new(
                    tauri_plugin_log::TargetKind::Folder {
                        path: dirs.logs.clone(),
                        file_name: Some("cartouche".into()),
                    },
                )])
                .max_file_size(5 * 1024 * 1024)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepSome(5))
                .level(if cfg!(debug_assertions) {
                    log::LevelFilter::Debug
                } else {
                    log::LevelFilter::Info
                })
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(prevent_default_plugin());
    #[cfg(windows)]
    {
        builder = builder.plugin(
            tauri_plugin_snap_layout::init()
                .button_id("win-max")
                .build(),
        );
    }
    builder = builder.register_asynchronous_uri_scheme_protocol(
        "cartouche",
        |ctx, request, responder| {
            let state = ctx.app_handle().state::<AppState>().inner().clone();
            // Lecture en mémoire seulement : réponse immédiate.
            responder.respond(crate::compile::protocol::respond(&state.pdf, &request));
        },
    );
    let app = builder
        .setup(move |app| {
            let handle = app.handle().clone();
            let rt = tauri::async_runtime::handle().inner().clone();
            let mut opts = CoreOptions::new(dirs.clone(), Arc::new(TauriSink(handle.clone())));
            opts.process_start_ms = process_start_ms;
            opts.open_request = open_request.clone();
            let core = Core::new(rt, opts);
            app.manage(AppState(core.clone()));
            // Fond de fenêtre selon le thème système (pas de flash blanc).
            if let Some(w) = app.get_webview_window("main") {
                let dark = matches!(w.theme(), Ok(tauri::Theme::Dark));
                let c = if dark {
                    tauri::window::Color(0x14, 0x16, 0x19, 0xff)
                } else {
                    tauri::window::Color(0xE9, 0xEB, 0xED, 0xff)
                };
                let _ = w.set_background_color(Some(c));
                // Barre de titre native (WIN-03).
                if core.setting_bool("window.nativeTitleBar") {
                    let _ = w.set_decorations(true);
                }
                #[cfg(feature = "devpage")]
                let _ = w.show();
            }
            start_background(core.clone());
            if dump_metrics {
                let c = core.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                    let snap = crate::ipc::commands::app::metrics_snapshot(&c);
                    println!("{}", serde_json::to_string(&snap).unwrap_or_default());
                    c.shutdown();
                    std::process::exit(0);
                });
            }
            Ok(())
        })
        .invoke_handler(crate::ipc::handler())
        .build(tauri::generate_context!())
        .expect("construction de l'application Tauri");
    app.run(|handle, ev| {
        if let RunEvent::Exit = ev
            && let Some(s) = handle.try_state::<AppState>()
        {
            s.shutdown();
        }
    });
}

/// Tâches de fond : sondage Ollama, alimentation, purge des auto-écritures.
pub fn start_background(core: Arc<Core>) {
    let host = core.setting_str("ai.ollamaHost").unwrap_or_default();
    core.ollama
        .configure(&host, core.setting_bool("ai.enabled"));
    core.ollama.start_polling();
    let c = Arc::downgrade(&core);
    core.rt.spawn(async move {
        let mut last = crate::sys::power::status();
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(crate::sys::power::POLL_SECS)).await;
            let Some(core) = c.upgrade() else { return };
            let now = tokio::task::spawn_blocking(crate::sys::power::status)
                .await
                .unwrap_or(last);
            if now != last {
                core.emitter.emit(events::POWER_CHANGED, &now);
                last = now;
            }
            core.selfw.purge();
        }
    });
}
