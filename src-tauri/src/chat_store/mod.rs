// SPDX-License-Identifier: GPL-3.0-or-later
//! Conversations JSONL (AI-15) : `.cartouche/chats/<id>.jsonl` dans le projet,
//! sinon dans le dossier de configuration. Première ligne : métadonnées.

use std::io::Write;
use std::path::{Path, PathBuf};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::ipc::error::IpcError;
use crate::ipc::types::*;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Line {
    Meta { meta: ConversationMeta },
    Turn { turn: ChatTurnRecord },
}

pub struct ChatStore {
    global: PathBuf,
    project: Mutex<Option<PathBuf>>,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

impl ChatStore {
    pub fn new(global: PathBuf) -> Self {
        Self {
            global,
            project: Mutex::new(None),
        }
    }

    pub fn set_project(&self, dir: Option<PathBuf>) {
        *self.project.lock() = dir;
    }

    fn dir(&self) -> PathBuf {
        self.project
            .lock()
            .clone()
            .unwrap_or_else(|| self.global.clone())
    }

    fn path(&self, id: &str) -> Result<PathBuf, IpcError> {
        if !valid_id(id) {
            return Err(IpcError::not_found("Conversation"));
        }
        Ok(self.dir().join(format!("{id}.jsonl")))
    }

    fn read(path: &Path) -> Option<Conversation> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut meta: Option<ConversationMeta> = None;
        let mut turns = Vec::new();
        for l in text.lines() {
            match serde_json::from_str::<Line>(l) {
                Ok(Line::Meta { meta: m }) => meta = Some(m),
                Ok(Line::Turn { turn }) => turns.push(turn),
                Err(_) => {} // Ligne tronquée (arrêt brutal) : ignorée.
            }
        }
        let mut meta = meta?;
        meta.turn_count = turns.len() as u32;
        if let Some(last) = turns.last() {
            meta.updated_at_ms = meta.updated_at_ms.max(last.at_ms);
        }
        Some(Conversation { meta, turns })
    }

    pub fn list(&self) -> Vec<ConversationMeta> {
        let mut v: Vec<ConversationMeta> = std::fs::read_dir(self.dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
            .filter_map(|e| Self::read(&e.path()).map(|c| c.meta))
            .collect();
        v.sort_by_key(|b| std::cmp::Reverse(b.updated_at_ms));
        v
    }

    pub fn create(&self, title: &str, model: Option<String>) -> Result<ConversationMeta, IpcError> {
        let dir = self.dir();
        if let Some(proj) = dir
            .parent()
            .filter(|p| p.file_name().is_some_and(|n| n == ".cartouche"))
            .and_then(|p| p.parent())
        {
            crate::project::workspace::ensure_cartouche_dir(proj)
                .map_err(|e| IpcError::io(&e, "Création de .cartouche impossible"))?;
        }
        std::fs::create_dir_all(&dir)
            .map_err(|e| IpcError::io(&e, "Création du dossier des conversations impossible"))?;
        let now = now_ms();
        let meta = ConversationMeta {
            id: uuid::Uuid::new_v4().to_string(),
            title: title.chars().take(200).collect(),
            model,
            created_at_ms: now,
            updated_at_ms: now,
            turn_count: 0,
        };
        let line = serde_json::to_string(&Line::Meta { meta: meta.clone() }).map_err(|e| {
            IpcError::internal(format!(
                "Enregistrement de la conversation impossible : {e}"
            ))
        })? + "\n";
        crate::files::atomic::write_atomic(
            &dir.join(format!("{}.jsonl", meta.id)),
            line.as_bytes(),
        )
        .map_err(|e| IpcError::io(&e, "Création de la conversation impossible"))?;
        Ok(meta)
    }

    pub fn load(&self, id: &str) -> Result<Conversation, IpcError> {
        Self::read(&self.path(id)?).ok_or_else(|| IpcError::not_found("Conversation"))
    }

    pub fn append(&self, id: &str, turns: &[ChatTurnRecord]) -> Result<ConversationMeta, IpcError> {
        let p = self.path(id)?;
        if !p.exists() {
            return Err(IpcError::not_found("Conversation"));
        }
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&p)
            .map_err(|e| IpcError::io(&e, "Enregistrement de la conversation impossible"))?;
        let mut buf = String::new();
        for t in turns {
            buf.push_str(
                &serde_json::to_string(&Line::Turn { turn: t.clone() }).map_err(|e| {
                    IpcError::internal(format!(
                        "Enregistrement de la conversation impossible : {e}"
                    ))
                })?,
            );
            buf.push('\n');
        }
        f.write_all(buf.as_bytes())
            .and_then(|_| f.sync_data())
            .map_err(|e| IpcError::io(&e, "Enregistrement de la conversation impossible"))?;
        let mut c = self.load(id)?;
        c.meta.updated_at_ms = c.meta.updated_at_ms.max(now_ms());
        Ok(c.meta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(id: &str, role: ChatRole, at: i64) -> ChatTurnRecord {
        ChatTurnRecord {
            id: id.into(),
            role,
            content: "texte".into(),
            model: None,
            at_ms: at,
            chips: vec![],
            stats: None,
            error: None,
        }
    }

    #[test]
    fn create_append_list_load() {
        let d = tempfile::tempdir().unwrap();
        let s = ChatStore::new(d.path().join("global"));
        let a = s
            .create("Première conversation", Some("qwen3.5:4b".into()))
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let b = s.create("Seconde", None).unwrap();
        s.append(
            &a.id,
            &[
                turn("t1", ChatRole::User, now_ms() + 10),
                turn("t2", ChatRole::Assistant, now_ms() + 20),
            ],
        )
        .unwrap();
        let l = s.list();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].id, a.id, "tri par updatedAtMs décroissant");
        assert_eq!(l[0].turn_count, 2);
        assert_eq!(s.load(&b.id).unwrap().turns.len(), 0);
        assert_eq!(
            s.load("../x").unwrap_err().code,
            crate::ipc::error::ErrorCode::NotFound
        );
        assert_eq!(
            s.append("absent", &[]).unwrap_err().code,
            crate::ipc::error::ErrorCode::NotFound
        );
        // Projet : .cartouche/.gitignore créé.
        let proj = d.path().join("proj");
        std::fs::create_dir_all(&proj).unwrap();
        s.set_project(Some(proj.join(".cartouche/chats")));
        assert!(s.list().is_empty());
        s.create("p", None).unwrap();
        assert!(proj.join(".cartouche/.gitignore").exists());
        // Ligne tronquée ignorée.
        let c = s.list()[0].clone();
        let p = proj
            .join(".cartouche/chats")
            .join(format!("{}.jsonl", c.id));
        std::fs::OpenOptions::new()
            .append(true)
            .open(&p)
            .unwrap()
            .write_all(b"{\"kind\":\"turn\",\"tu")
            .unwrap();
        assert_eq!(s.load(&c.id).unwrap().turns.len(), 0);
    }
}
