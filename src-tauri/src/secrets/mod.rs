// SPDX-License-Identifier: GPL-3.0-or-later
//! Stockage des secrets (cles API des fournisseurs distants, Palier 1). Sur
//! Windows, les cles vont dans le Credential Manager via `keyring` ; elles ne
//! sont jamais ecrites en clair dans les reglages ni journalisees. Une
//! implementation en memoire sert aux tests, sans dependre du trousseau de l'OS.
#![allow(dead_code)] // Branche a l'IPC au Palier 1b (provider_set_key, etc.).

use crate::ipc::error::{ErrorCode, IpcError};

/// Service sous lequel les cles sont rangees dans le trousseau de l'OS.
pub const SERVICE: &str = "fr.cartouche.app";

/// Magasin de secrets : une cle par compte (identifiant de fournisseur).
pub trait SecretStore: Send + Sync {
    fn set(&self, account: &str, secret: &str) -> Result<(), IpcError>;
    /// `Ok(None)` si aucune cle n'est enregistree pour ce compte.
    fn get(&self, account: &str) -> Result<Option<String>, IpcError>;
    fn delete(&self, account: &str) -> Result<(), IpcError>;
    fn has(&self, account: &str) -> bool {
        matches!(self.get(account), Ok(Some(_)))
    }
}

/// Magasin adosse au trousseau de l'OS (Credential Manager sous Windows,
/// Keychain sous macOS, keyutils sous Linux).
pub struct KeyringStore;

impl SecretStore for KeyringStore {
    fn set(&self, account: &str, secret: &str) -> Result<(), IpcError> {
        entry(account)?.set_password(secret).map_err(map_err)
    }
    fn get(&self, account: &str) -> Result<Option<String>, IpcError> {
        match entry(account)?.get_password() {
            Ok(s) => Ok(Some(s)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(map_err(e)),
        }
    }
    fn delete(&self, account: &str) -> Result<(), IpcError> {
        match entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(map_err(e)),
        }
    }
}

fn entry(account: &str) -> Result<keyring::Entry, IpcError> {
    if account.trim().is_empty() {
        return Err(IpcError::new(
            ErrorCode::InvalidArgument,
            "Identifiant de fournisseur vide.",
        ));
    }
    keyring::Entry::new(SERVICE, account).map_err(map_err)
}

fn map_err(e: keyring::Error) -> IpcError {
    // Le message ne contient jamais la valeur du secret.
    IpcError::new(ErrorCode::Internal, format!("Trousseau de l'OS : {e}"))
}

/// Magasin en memoire (tests, environnements sans trousseau).
#[derive(Default)]
pub struct MemoryStore(parking_lot::Mutex<std::collections::HashMap<String, String>>);

impl SecretStore for MemoryStore {
    fn set(&self, account: &str, secret: &str) -> Result<(), IpcError> {
        self.0
            .lock()
            .insert(account.to_string(), secret.to_string());
        Ok(())
    }
    fn get(&self, account: &str) -> Result<Option<String>, IpcError> {
        Ok(self.0.lock().get(account).cloned())
    }
    fn delete(&self, account: &str) -> Result<(), IpcError> {
        self.0.lock().remove(account);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_roundtrip() {
        let s = MemoryStore::default();
        assert!(!s.has("openai"));
        s.set("openai", "sk-123").unwrap();
        assert_eq!(s.get("openai").unwrap().as_deref(), Some("sk-123"));
        assert!(s.has("openai"));
        s.delete("openai").unwrap();
        assert_eq!(s.get("openai").unwrap(), None);
        // delete idempotent, aucune erreur si la cle est absente.
        s.delete("openai").unwrap();
    }

    #[test]
    fn empty_account_rejected() {
        let e = entry("  ").unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidArgument);
    }
}
