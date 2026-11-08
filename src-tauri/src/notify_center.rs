// SPDX-License-Identifier: GPL-3.0-or-later
//! Notifications créées par le cœur (`app://notify`) et traitement de leurs actions.

use std::collections::HashMap;

use parking_lot::Mutex;

use crate::ipc::error::IpcError;
use crate::ipc::events::{self, Emitter};
use crate::ipc::types::*;

/// Action à exécuter côté cœur quand l'utilisateur clique.
#[derive(Debug, Clone, PartialEq)]
pub enum CoreAction {
    /// Rien côté cœur (l'action est traitée par le frontend).
    None,
    SetRoot(String),
    OllamaStart,
    MiktexAutoInstall,
    TectonicDownload,
}

pub struct NotifyCenter {
    emitter: Emitter,
    actions: Mutex<HashMap<(String, String), CoreAction>>,
}

impl NotifyCenter {
    pub fn new(emitter: Emitter) -> Self {
        Self {
            emitter,
            actions: Mutex::new(HashMap::new()),
        }
    }

    pub fn publish(&self, n: AppNotification, actions: Vec<(String, CoreAction)>) {
        let mut a = self.actions.lock();
        a.retain(|(id, _), _| id != &n.id);
        for (aid, act) in actions {
            a.insert((n.id.clone(), aid), act);
        }
        drop(a);
        self.emitter.emit(events::APP_NOTIFY, &n);
    }

    pub fn simple(
        &self,
        level: NotificationLevel,
        source: NotificationSource,
        message: &str,
        detail: Option<String>,
    ) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        self.publish(
            AppNotification {
                id: id.clone(),
                level,
                source,
                message: message.into(),
                detail,
                actions: vec![],
                sticky: level == NotificationLevel::Error,
                progress: None,
            },
            vec![],
        );
        id
    }

    pub fn warning(&self, source: NotificationSource, message: &str, detail: Option<String>) {
        self.simple(NotificationLevel::Warning, source, message, detail);
    }

    /// « Plusieurs documents racine possibles » avec un choix par candidat (PRJ-02).
    pub fn ambiguous_root(&self, candidates: &[String]) {
        let id = "project-ambiguous-root".to_string();
        let mut acts = Vec::new();
        let mut ui = Vec::new();
        for (i, c) in candidates.iter().take(8).enumerate() {
            let aid = format!("root-{i}");
            ui.push(NotificationAction {
                id: aid.clone(),
                label: c.clone(),
            });
            acts.push((aid, CoreAction::SetRoot(c.clone())));
        }
        self.publish(
            AppNotification {
                id,
                level: NotificationLevel::Info,
                source: NotificationSource::Project,
                message: "Plusieurs documents racine possibles.".into(),
                detail: Some("Choisissez le document à compiler.".into()),
                actions: ui,
                sticky: true,
                progress: None,
            },
            acts,
        );
    }

    /// `app_notify_action` : renvoie l'action côté cœur à exécuter.
    pub fn take_action(&self, id: &str, action_id: &str) -> Result<CoreAction, IpcError> {
        let a = self.actions.lock();
        if !a.keys().any(|(n, _)| n == id) {
            return Err(IpcError::not_found("Notification"));
        }
        Ok(a.get(&(id.to_string(), action_id.to_string()))
            .cloned()
            .unwrap_or(CoreAction::None))
    }
}
