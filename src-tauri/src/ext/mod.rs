// SPDX-License-Identifier: GPL-3.0-or-later
//! Points d'extension v1 et v2 (section 3.7). Seules les implémentations
//! utilisées par le MVP existent (`EditorContextSource` par le projet,
//! `CompileApi` par le service de compilation).

pub mod agents;
pub mod edits;

use crate::ipc::error::IpcError;
use crate::ipc::types::*;

/// Contexte de l'éditeur (serveur MCP v1) : fichier actif, texte, sélection.
pub trait EditorContextSource: Send + Sync {
    fn active_file(&self) -> Option<RelPath>;
    /// Texte du tampon s'il est sale, sinon du disque.
    fn text(&self, rel: &str) -> Option<String>;
    fn selection(&self) -> Option<SelectionReport>;
}

/// Compilation pilotable par un agent (déclencheur `api`).
pub trait CompileApi: Send + Sync {
    fn compile(&self, kind: CompileKind) -> Result<CompileAck, IpcError>;
    fn status(&self) -> CompileStatus;
}

impl EditorContextSource for crate::state::Core {
    fn active_file(&self) -> Option<RelPath> {
        self.project().and_then(|p| p.active.read().clone())
    }
    fn text(&self, rel: &str) -> Option<String> {
        let p = self.project()?;
        if let Some(t) = p.overlay.read().get(rel) {
            return Some(t.clone());
        }
        crate::files::read_file(&p.dir, rel, None)
            .ok()
            .map(|c| c.text)
    }
    fn selection(&self) -> Option<SelectionReport> {
        self.project().and_then(|p| p.selection.read().clone())
    }
}

impl CompileApi for crate::compile::service::CompileService {
    fn compile(&self, kind: CompileKind) -> Result<CompileAck, IpcError> {
        self.start(&CompileStartReq {
            kind,
            trigger: CompileTrigger::Api,
            recipe: None,
            root_rel: None,
        })
    }
    fn status(&self) -> CompileStatus {
        crate::compile::service::CompileService::status(self)
    }
}
