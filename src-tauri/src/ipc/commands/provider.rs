// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes 66 à 70 : fournisseurs d'IA distants (liste, édition, clé, modèles).
//! La clé API n'est jamais renvoyée ni journalisée ; aucun appel distant hors
//! d'un `provider_models` explicite.

use super::St;
use crate::ipc::error::R;
use crate::ipc::types::*;

#[tauri::command]
pub async fn provider_list(st: St<'_>) -> R<Vec<ProviderInfo>> {
    Ok(st.providers.list())
}

#[tauri::command]
pub async fn provider_upsert(st: St<'_>, req: ProviderUpsertReq) -> R<ProviderInfo> {
    st.providers.upsert(req)
}

#[tauri::command]
pub async fn provider_remove(st: St<'_>, req: IdReq) -> R<()> {
    st.providers.remove(&req.id)
}

#[tauri::command]
pub async fn provider_set_key(st: St<'_>, req: ProviderSetKeyReq) -> R<()> {
    st.providers.set_key(&req.id, &req.key)
}

#[tauri::command]
pub async fn provider_models(st: St<'_>, req: IdReq) -> R<Vec<ModelInfo>> {
    st.providers.models(&req.id).await
}
