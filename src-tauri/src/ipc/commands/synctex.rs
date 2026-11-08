// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes 43 à 45 : SyncTeX.

use std::path::PathBuf;

use super::St;
use crate::ipc::error::R;
use crate::ipc::types::*;
use crate::state::Core;

fn cli(core: &Core) -> Option<PathBuf> {
    if core.setting_str("synctex.backend").as_deref() == Some("native") {
        return None;
    }
    core.tex().tools.get(&TexTool::Synctex).map(PathBuf::from)
}

pub async fn forward(core: &Core, req: SyncForwardReq) -> R<SyncForwardResult> {
    let p = core.require_project()?;
    let abs = crate::files::paths::resolve_in(&p.dir, &req.rel)?;
    core.synctex
        .forward(&abs, req.line, req.column, cli(core).as_deref())
        .await
}

pub async fn inverse(core: &Core, req: SyncInverseReq) -> R<Option<SyncInverseResult>> {
    let p = core.require_project()?;
    let hit = core
        .synctex
        .inverse(&req.build_id, req.page, req.x, req.y, cli(core).as_deref())
        .await?;
    Ok(hit.map(|(abs, line, column)| {
        let abs = crate::files::paths::canonical(&abs).unwrap_or(abs);
        SyncInverseResult {
            file: FileLoc {
                rel: crate::files::paths::to_rel(&p.dir, &abs),
                abs: crate::files::paths::display_abs(&abs),
            },
            line,
            column,
        }
    }))
}

#[tauri::command]
pub async fn synctex_forward(st: St<'_>, req: SyncForwardReq) -> R<SyncForwardResult> {
    forward(&st, req).await
}

#[tauri::command]
pub async fn synctex_inverse(st: St<'_>, req: SyncInverseReq) -> R<Option<SyncInverseResult>> {
    inverse(&st, req).await
}

#[tauri::command]
pub async fn synctex_status(st: St<'_>) -> R<SynctexStatus> {
    Ok(st.synctex.status(cli(&st).is_some()))
}
