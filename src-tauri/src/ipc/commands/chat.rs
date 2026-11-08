// SPDX-License-Identifier: GPL-3.0-or-later
//! Commandes 61 à 64 : historique des conversations.

use super::St;
use crate::ipc::error::R;
use crate::ipc::types::*;

#[tauri::command]
pub async fn chat_list(st: St<'_>) -> R<Vec<ConversationMeta>> {
    Ok(st.chats.list())
}

#[tauri::command]
pub async fn chat_create(st: St<'_>, req: ChatCreateReq) -> R<ConversationMeta> {
    st.chats.create(&req.title, req.model)
}

#[tauri::command]
pub async fn chat_load(st: St<'_>, req: IdReq) -> R<Conversation> {
    st.chats.load(&req.id)
}

#[tauri::command]
pub async fn chat_append(st: St<'_>, req: ChatAppendReq) -> R<ConversationMeta> {
    st.chats.append(&req.id, &req.turns)
}
