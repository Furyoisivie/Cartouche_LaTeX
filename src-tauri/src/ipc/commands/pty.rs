// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes 46 à 53 : terminal. La sortie part en binaire brut
//! (`InvokeResponseBody::Raw`) ; repli texte si `CARTOUCHE_PTY_TEXT=1` (TRM-02).

use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::Mutex;
use tauri::AppHandle;
use tauri::ipc::{Channel, InvokeResponseBody};

use super::St;
use crate::ipc::error::{ErrorCode, IpcError, R};
use crate::ipc::types::*;
use crate::pty::service::Utf8Carry;
use crate::pty::{PtyOutput, SpawnParams};
use crate::state::Core;

pub struct ChannelOutput {
    ch: Channel<InvokeResponseBody>,
    text: Option<Mutex<Utf8Carry>>,
}

impl ChannelOutput {
    pub fn new(ch: Channel<InvokeResponseBody>) -> Arc<Self> {
        let text = std::env::var("CARTOUCHE_PTY_TEXT")
            .ok()
            .filter(|v| v == "1")
            .map(|_| Mutex::new(Utf8Carry::default()));
        Arc::new(Self { ch, text })
    }
}

impl PtyOutput for ChannelOutput {
    fn send(&self, data: &[u8]) -> bool {
        let body = match &self.text {
            None => InvokeResponseBody::Raw(data.to_vec()),
            Some(c) => {
                let s = c.lock().push(data);
                if s.is_empty() {
                    return true;
                }
                InvokeResponseBody::Json(serde_json::to_string(&s).unwrap_or_default())
            }
        };
        self.ch.send(body).is_ok()
    }
}

fn user_profiles(core: &Core) -> Vec<TerminalProfileConfig> {
    serde_json::from_value(core.setting("terminal.profiles")).unwrap_or_default()
}

pub fn profiles(core: &Core) -> Vec<TerminalProfile> {
    core.pty.cache.get(
        &user_profiles(core),
        core.setting_str("ai.chatModel").as_deref(),
    )
}

/// Arguments effectifs d'un lancement. Le webview ne choisit jamais une ligne de commande : un
/// `argsOverride` n'est accepté que s'il est identique aux `args` d'une entrée du sous-menu du
/// profil, résolu par le cœur à partir des profils intégrés et de `terminal.profiles` (réglage
/// utilisateur, jamais projet). Un `workspace.json` hostile ne peut donc rien lancer d'autre que les
/// commandes déjà proposées par l'interface (B-1 de la revue).
pub fn checked_args(prof: &TerminalProfile, args_override: Option<&[String]>) -> R<Vec<String>> {
    match args_override {
        None => Ok(prof.args.clone()),
        Some(a) if a == prof.args.as_slice() => Ok(prof.args.clone()),
        Some(a) => prof
            .submenu
            .iter()
            .find(|s| s.args.as_slice() == a)
            .map(|s| s.args.clone())
            .ok_or_else(|| {
                IpcError::new(
                    ErrorCode::Restricted,
                    format!(
                        "Arguments refusés pour le profil « {} » : seules les commandes de son sous-menu peuvent être lancées.",
                        prof.label
                    ),
                )
            }),
    }
}

/// Paramètres de lancement d'un profil (cwd, variables injectées, TRM-01).
pub fn spawn_params(core: &Core, req: &PtySpawnReq) -> R<SpawnParams> {
    let all = profiles(core);
    let prof = all
        .iter()
        .find(|p| p.id == req.profile_id)
        .ok_or_else(|| IpcError::not_found(format!("Profil « {} »", req.profile_id)))?;
    let exe = prof
        .resolved_exe
        .clone()
        .map(PathBuf::from)
        .ok_or_else(|| {
            IpcError::unavailable(prof.unavailable_reason.clone().unwrap_or_default())
        })?;
    let project = core.project();
    let home = dirs::home_dir().unwrap_or_else(std::env::temp_dir);
    let root_abs = project
        .as_ref()
        .and_then(|p| p.root_rel().map(|r| p.dir.join(r)));
    let cwd = match prof.cwd {
        ProfileCwd::Home => home.clone(),
        ProfileCwd::ProjectDir => project
            .as_ref()
            .map(|p| p.dir.clone())
            .unwrap_or(home.clone()),
        ProfileCwd::RootDocDir => root_abs
            .as_ref()
            .and_then(|r| r.parent().map(|x| x.to_path_buf()))
            .or_else(|| project.as_ref().map(|p| p.dir.clone()))
            .unwrap_or(home.clone()),
    };
    let mut env = prof.env.clone();
    if let Some(p) = &project {
        env.insert(
            "CARTOUCHE_PROJECT".into(),
            crate::files::paths::display_abs(&p.dir),
        );
    }
    if let Some(r) = &root_abs {
        env.insert("CARTOUCHE_ROOT".into(), crate::files::paths::display_abs(r));
    }
    if prof.id == "ollama"
        && let Some(h) = core.setting_str("ai.ollamaHost")
        && h != "http://127.0.0.1:11434"
    {
        env.insert(
            "OLLAMA_HOST".into(),
            h.trim_start_matches("http://").to_string(),
        );
    }
    // Profil pwsh résolu en Windows PowerShell 5.1 : mêmes arguments.
    let args = checked_args(prof, req.args_override.as_deref())?;
    let n = core
        .pty
        .list()
        .iter()
        .filter(|s| s.profile_id == prof.id)
        .count()
        + 1;
    Ok(SpawnParams {
        profile_id: prof.id.clone(),
        title: format!("{} {n}", prof.label),
        exe,
        args,
        cwd,
        env,
        cols: req.cols,
        rows: req.rows,
    })
}

#[tauri::command]
pub async fn pty_profiles(st: St<'_>) -> R<Vec<TerminalProfile>> {
    let core = st.0.clone();
    tokio::task::spawn_blocking(move || profiles(&core))
        .await
        .map_err(|e| crate::ipc::error::IpcError::task(&e))
}

#[tauri::command]
pub async fn pty_spawn(
    _app: AppHandle,
    st: St<'_>,
    req: PtySpawnReq,
    on_data: Channel<InvokeResponseBody>,
) -> R<PtySession> {
    // Les refus de `spawn_params` (profil inconnu, arguments refusés) gardent leur code.
    let params = spawn_params(&st, &req)?;
    st.pty
        .spawn(params, ChannelOutput::new(on_data))
        .map_err(|e| {
            if e.code == ErrorCode::SpawnFailed {
                e
            } else {
                IpcError::new(ErrorCode::SpawnFailed, e.message)
            }
        })
}

#[tauri::command]
pub async fn pty_write(st: St<'_>, req: PtyWriteReq) -> R<()> {
    st.pty.write(&req.session_id, &req.data)
}

#[tauri::command]
pub async fn pty_resize(st: St<'_>, req: PtyResizeReq) -> R<()> {
    st.pty.resize(&req.session_id, req.cols, req.rows)
}

#[tauri::command]
pub async fn pty_kill(st: St<'_>, req: SessionIdReq) -> R<()> {
    st.pty.kill(&req.session_id)
}

#[tauri::command]
pub async fn pty_list(st: St<'_>) -> R<Vec<PtySession>> {
    Ok(st.pty.list())
}

#[tauri::command]
pub async fn pty_attach(
    st: St<'_>,
    req: SessionIdReq,
    on_data: Channel<InvokeResponseBody>,
) -> R<PtyAttachResult> {
    st.pty.attach(&req.session_id, ChannelOutput::new(on_data))
}

#[tauri::command]
pub async fn pty_foreground(st: St<'_>, req: SessionIdReq) -> R<PtyForeground> {
    let pty = st.pty.clone();
    tokio::task::spawn_blocking(move || pty.foreground(&req.session_id))
        .await
        .map_err(|e| crate::ipc::error::IpcError::task(&e))?
}
