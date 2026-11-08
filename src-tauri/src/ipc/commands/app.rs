// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes 1 à 6 : application et système.

use tauri::AppHandle;

use super::St;
use crate::ipc::error::R;
use crate::ipc::types::*;
use crate::notify_center::CoreAction;

pub const IPC_VERSION: u32 = 1;

pub fn app_info(core: &crate::state::Core, webview_version: Option<String>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        ipc_version: IPC_VERSION,
        platform: if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::Macos
        } else {
            Platform::Linux
        },
        arch: std::env::consts::ARCH.to_string(),
        config_dir: crate::files::paths::display_abs(&core.dirs.config),
        data_dir: crate::files::paths::display_abs(&core.dirs.data),
        log_dir: crate::files::paths::display_abs(&core.dirs.logs),
        debug: cfg!(debug_assertions),
        webview_version,
    }
}

pub fn bootstrap(core: &crate::state::Core, webview_version: Option<String>) -> Bootstrap {
    Bootstrap {
        app: app_info(core, webview_version),
        settings: core.settings.lock().snapshot(),
        keybindings: core.keybindings.lock().clone(),
        recent: core.recents.lock().list(),
        first_run: core.first_run,
        open_request: std::mem::take(&mut *core.open_request.lock()),
        process_start_at_ms: core.process_start_ms,
    }
}

#[tauri::command]
pub async fn app_bootstrap(_app: AppHandle, st: St<'_>) -> R<Bootstrap> {
    let wv = tauri::webview_version().ok();
    Ok(bootstrap(&st, wv))
}

#[tauri::command]
pub async fn app_metrics_report(st: St<'_>, req: MetricsReport) -> R<()> {
    st.metrics.report(req.marks);
    Ok(())
}

pub fn metrics_snapshot(core: &crate::state::Core) -> MetricsSnapshot {
    let (core_rss, webview) = crate::metrics::memory();
    let (dur, count) = core.compile.metrics();
    MetricsSnapshot {
        process_start_at_ms: core.process_start_ms,
        marks: core.metrics.marks(),
        compile: CompileMetrics {
            last_duration_ms: dur,
            last_overhead_ms: *core.metrics.last_overhead_ms.lock(),
            count,
        },
        synctex: core.synctex.metrics(),
        ai: AiMetrics {
            last_first_token_ms: *core.ollama.last_first_token_ms.lock(),
            last_tokens_per_second: *core.ollama.last_tps.lock(),
        },
        memory: MemoryMetrics {
            core_rss_bytes: core_rss,
            webview_rss_bytes: webview,
            pty_count: core.pty.count(),
        },
    }
}

#[tauri::command]
pub async fn app_metrics_get(st: St<'_>) -> R<MetricsSnapshot> {
    let core = st.0.clone();
    tokio::task::spawn_blocking(move || metrics_snapshot(&core))
        .await
        .map_err(|e| crate::ipc::error::IpcError::internal(e.to_string()))
}

#[tauri::command]
pub async fn app_notify_action(_app: AppHandle, st: St<'_>, req: AppNotifyActionReq) -> R<()> {
    match st.notify.take_action(&req.id, &req.action_id)? {
        CoreAction::None => {}
        CoreAction::SetRoot(r) => {
            st.set_root(Some(r))?;
        }
        CoreAction::OllamaStart => {
            let o = st.ollama.clone();
            st.rt.spawn(async move {
                let _ = o.start_server().await;
            });
        }
        CoreAction::MiktexAutoInstall => {
            super::env::set_autoinstall(&st, MiktexAutoInstall::Yes).await?;
        }
        CoreAction::TectonicDownload => {}
    }
    Ok(())
}

#[tauri::command]
pub async fn sys_keyboard_layout() -> R<KeyboardLayoutInfo> {
    Ok(crate::sys::keyboard::detect())
}

#[tauri::command]
pub async fn sys_hardware(st: St<'_>) -> R<HardwareInfo> {
    let mut h = st.hardware.clone();
    let p = crate::sys::power::status();
    h.on_battery = p.on_battery;
    h.power_saver = p.power_saver;
    Ok(h)
}
