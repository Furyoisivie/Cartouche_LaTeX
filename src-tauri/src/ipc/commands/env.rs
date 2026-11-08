// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes 7 à 10 : environnement TeX.

use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

use super::St;
use crate::ipc::error::{ErrorCode, IpcError, R};
use crate::ipc::events::{self, Throttle};
use crate::ipc::types::*;
use crate::state::Core;

#[tauri::command]
pub async fn env_detect(_app: AppHandle, st: St<'_>, req: EnvDetectReq) -> R<EnvReport> {
    Ok(st.0.env_detect(req.force).await)
}

pub async fn download_tectonic(core: &std::sync::Arc<Core>) -> R<TectonicInstall> {
    let art = crate::tex_detect::tectonic_dl::artifact().ok_or_else(|| {
        IpcError::unavailable(
            "Le téléchargement de Tectonic n'est proposé que sous Windows x64 au MVP.",
        )
    })?;
    let cancel = {
        let mut g = core.tectonic_cancel.lock();
        if g.is_some() {
            return Err(IpcError::new(
                ErrorCode::Busy,
                "Un téléchargement de Tectonic est déjà en cours.",
            ));
        }
        let c = CancellationToken::new();
        *g = Some(c.clone());
        c
    };
    let dest = crate::tex_detect::tectonic_dl::install_dir(&core.dirs.tools());
    let throttle = Throttle::per_second(4);
    let em = core.emitter.clone();
    let r =
        crate::tex_detect::tectonic_dl::download(&core.http, &art, &dest, cancel, |rcv, total| {
            if throttle.allow("t") || Some(rcv) == total {
                em.emit(
                    events::TECTONIC_PROGRESS,
                    &DownloadProgressEvent {
                        received_bytes: rcv,
                        total_bytes: total,
                    },
                );
            }
        })
        .await;
    core.tectonic_cancel.lock().take();
    let exe = r?;
    let version = match crate::proc::run_probe(
        &exe,
        &["--version"],
        std::time::Duration::from_secs(10),
    )
    .await
    {
        Some((_, out)) => crate::tex_detect::parse_tectonic_version(&out).ok_or_else(|| {
            IpcError::new(
                ErrorCode::Integrity,
                "tectonic --version n'a pas répondu comme attendu.",
            )
        })?,
        None => {
            return Err(IpcError::new(
                ErrorCode::Integrity,
                "Tectonic installé mais ne démarre pas.",
            ));
        }
    };
    // Détection relancée pour intégrer l'outil.
    core.env_detect(true).await;
    Ok(TectonicInstall {
        path: crate::files::paths::display_abs(&exe),
        version,
    })
}

#[tauri::command]
pub async fn tectonic_download(_app: AppHandle, st: St<'_>) -> R<TectonicInstall> {
    download_tectonic(&st.0).await
}

#[tauri::command]
pub async fn tectonic_download_cancel(st: St<'_>) -> R<bool> {
    Ok(match st.tectonic_cancel.lock().as_ref() {
        Some(c) => {
            c.cancel();
            true
        }
        None => false,
    })
}

pub async fn set_autoinstall(core: &Core, mode: MiktexAutoInstall) -> R<TexDistribution> {
    let tex = core.tex();
    if tex.kind != TexDistributionKind::Miktex {
        return Err(IpcError::unavailable(
            "MiKTeX n'est pas la distribution détectée.",
        ));
    }
    let initexmf = tex
        .tools
        .get(&TexTool::Initexmf)
        .cloned()
        .ok_or_else(|| IpcError::unavailable("initexmf introuvable."))?;
    let m = crate::tex_detect::miktex::write_auto_install(std::path::Path::new(&initexmf), mode)
        .await
        .map_err(|e| IpcError::new(ErrorCode::SpawnFailed, e))?;
    let mut env = core.env.write();
    if let Some(r) = env.as_mut() {
        r.tex.miktex_auto_install = m;
        r.items = {
            let mut items = crate::tex_detect::tex_items(&r.tex);
            items.extend(
                r.items
                    .iter()
                    .filter(|i| {
                        !matches!(
                            i.id,
                            EnvComponentId::TexDistribution
                                | EnvComponentId::Latexmk
                                | EnvComponentId::Perl
                                | EnvComponentId::Engines
                                | EnvComponentId::Biber
                                | EnvComponentId::Synctex
                                | EnvComponentId::Tectonic
                        )
                    })
                    .cloned(),
            );
            items
        };
        return Ok(r.tex.clone());
    }
    Ok(tex)
}

#[tauri::command]
pub async fn tex_miktex_set_autoinstall(
    st: St<'_>,
    req: TexMiktexSetAutoinstallReq,
) -> R<TexDistribution> {
    set_autoinstall(&st, req.mode).await
}
