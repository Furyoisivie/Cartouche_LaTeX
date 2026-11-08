// SPDX-License-Identifier: GPL-3.0-or-later
//! Hôte d'agents (v2 : ACP, `codex app-server`) : session JSON-RPC sur stdio. Non implémenté.

use std::future::Future;
use std::pin::Pin;

use crate::ipc::error::IpcError;

pub type AgentFut<'a, T> = Pin<Box<dyn Future<Output = Result<T, IpcError>> + Send + 'a>>;

pub trait AgentHost: Send + Sync {
    /// Démarre un agent (processus enfant) et renvoie un identifiant de session.
    fn start(&self, command: &str, args: &[String]) -> AgentFut<'_, String>;
    /// Requête JSON-RPC.
    fn request(
        &self,
        session: &str,
        method: &str,
        params: serde_json::Value,
    ) -> AgentFut<'_, serde_json::Value>;
    fn stop(&self, session: &str) -> AgentFut<'_, ()>;
}
