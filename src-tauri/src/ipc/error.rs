// SPDX-License-Identifier: GPL-3.0-or-later
//! Erreur unique renvoyée par toutes les commandes (TS : `IpcError`).

use serde::{Deserialize, Serialize};

/// TS : `ErrorCode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    NoProject,
    NotFound,
    Exists,
    OutsideProject,
    Conflict,
    Io,
    Encoding,
    Binary,
    TooLarge,
    InvalidArgument,
    Busy,
    Unavailable,
    Cancelled,
    Timeout,
    SpawnFailed,
    Network,
    Integrity,
    OllamaOffline,
    ModelNotFound,
    Stale,
    Restricted,
    Internal,
}

/// Les messages sont rédigés en français, prêts à afficher.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{code:?}: {message}")]
pub struct IpcError {
    pub code: ErrorCode,
    pub message: String,
    pub details: Option<serde_json::Value>,
}

pub type R<T> = Result<T, IpcError>;

impl IpcError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: None,
        }
    }
    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.details = Some(details);
        self
    }
    pub fn no_project() -> Self {
        Self::new(ErrorCode::NoProject, "Aucun projet ouvert.")
    }
    pub fn not_found(what: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::NotFound, format!("{what} introuvable."))
    }
    pub fn invalid(msg: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidArgument, msg)
    }
    pub fn internal(msg: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, msg)
    }
    pub fn io(err: &std::io::Error, context: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::Io, format!("{context} : {}", io_message(err)))
    }
    pub fn unavailable(msg: impl Into<String>) -> Self {
        Self::new(ErrorCode::Unavailable, msg)
    }
    pub fn cancelled() -> Self {
        Self::new(ErrorCode::Cancelled, "Opération annulée.")
    }
}

/// Message d'E/S lisible en français pour les cas courants.
pub fn io_message(err: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match err.kind() {
        NotFound => "fichier ou dossier introuvable".into(),
        PermissionDenied => "accès refusé".into(),
        AlreadyExists => "le fichier existe déjà".into(),
        ReadOnlyFilesystem => "système de fichiers en lecture seule".into(),
        StorageFull => "disque plein".into(),
        _ => match err.raw_os_error() {
            // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
            Some(32) | Some(33) if cfg!(windows) => {
                "fichier verrouillé par un autre processus".into()
            }
            _ => err.to_string(),
        },
    }
}

impl From<std::io::Error> for IpcError {
    fn from(e: std::io::Error) -> Self {
        let code = match e.kind() {
            std::io::ErrorKind::NotFound => ErrorCode::NotFound,
            std::io::ErrorKind::AlreadyExists => ErrorCode::Exists,
            _ => ErrorCode::Io,
        };
        Self::new(code, io_message(&e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_with_null_details() {
        let e = IpcError::new(ErrorCode::OutsideProject, "x");
        assert_eq!(
            serde_json::to_string(&e).unwrap(),
            r#"{"code":"outsideProject","message":"x","details":null}"#
        );
    }
}
