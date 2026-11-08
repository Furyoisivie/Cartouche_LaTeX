// SPDX-License-Identifier: GPL-3.0-or-later
//! Diff unique pour toutes les sources de modification (3.7) : non branché au MVP.

use tokio::sync::oneshot;

use crate::ipc::types::{Pos, RelPath};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditOrigin {
    Assistant,
    Mcp,
    ClaudeIde,
    Fim,
}

#[derive(Debug, Clone)]
pub struct TextEdit {
    pub from: Pos,
    pub to: Pos,
    pub insert: String,
}

#[derive(Debug, Clone)]
pub struct EditProposal {
    pub origin: EditOrigin,
    pub rel: RelPath,
    pub edits: Vec<TextEdit>,
    pub base_version: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditDecision {
    Accepted,
    Rejected,
    Partial,
}

/// Courtier de propositions (événement `edit://proposed` et commande `edit_resolve` en v1).
pub trait EditProposalBroker: Send + Sync {
    fn propose(&self, p: EditProposal) -> oneshot::Receiver<EditDecision>;
}
