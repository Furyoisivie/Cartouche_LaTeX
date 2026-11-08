// SPDX-License-Identifier: GPL-3.0-or-later
//! Stockage des réglages : lecture, écriture atomique, fusion
//! `defaults ⊕ préréglage ⊕ user ⊕ project` (SET-01, SET-02, SET-04).

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::schema::{self, allowed_in_project, defaults_for, sensitive_in_project, validate};
use crate::files::atomic::write_atomic;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::types::{PerformancePreset, SettingsScope, SettingsSnapshot, now_ms};

pub const SCHEMA_VERSION_KEY: &str = "$schemaVersion";

/// Résultat de lecture d'un fichier JSON de réglages.
#[derive(Debug, Default)]
pub struct LoadOutcome {
    pub values: Map<String, Value>,
    /// Fichier illisible renommé en `settings.invalid-<horodatage>.json`.
    pub invalid_renamed_to: Option<PathBuf>,
}

/// Lit un fichier de réglages ; un fichier illisible est renommé et ignoré (3.6).
pub fn load_file(path: &Path) -> LoadOutcome {
    let Ok(bytes) = std::fs::read(path) else {
        return LoadOutcome::default();
    };
    let parsed: Option<Map<String, Value>> = serde_json::from_slice::<Value>(&bytes)
        .ok()
        .and_then(|v| v.as_object().cloned());
    match parsed {
        Some(mut m) => {
            m.remove(SCHEMA_VERSION_KEY);
            // Les clés inconnues ou invalides sont ignorées une à une (valeur par défaut).
            m.retain(|k, v| validate(k, v).is_ok());
            LoadOutcome {
                values: m,
                invalid_renamed_to: None,
            }
        }
        None => {
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "settings".into());
            let target = path.with_file_name(format!("{stem}.invalid-{}.json", now_ms()));
            let renamed = std::fs::rename(path, &target).ok().map(|_| target);
            LoadOutcome {
                values: Map::new(),
                invalid_renamed_to: renamed,
            }
        }
    }
}

pub fn save_file(path: &Path, values: &Map<String, Value>) -> Result<(), IpcError> {
    let mut out = Map::new();
    out.insert(SCHEMA_VERSION_KEY.into(), json!(1));
    for (k, v) in values {
        out.insert(k.clone(), v.clone());
    }
    let text = serde_json::to_string_pretty(&Value::Object(out))
        .map_err(|e| IpcError::internal(format!("Écriture des réglages impossible : {e}")))?
        + "\n";
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)
            .map_err(|e| IpcError::io(&e, "Création du dossier de configuration impossible"))?;
    }
    write_atomic(path, text.as_bytes())
        .map_err(|e| IpcError::io(&e, "Enregistrement des réglages impossible"))
}

/// Réglages en mémoire.
#[derive(Debug, Clone)]
pub struct SettingsStore {
    pub user_path: PathBuf,
    pub project_path: Option<PathBuf>,
    pub user: Map<String, Value>,
    pub project: Option<Map<String, Value>>,
    /// Préréglage détecté au premier lancement, si l'utilisateur n'en a pas choisi.
    pub detected_preset: PerformancePreset,
    /// Dossier approuvé (PRJ-06). Faux par défaut à l'ouverture : tant que le cœur n'a pas établi
    /// la confiance, les clés de `PROJECT_SENSITIVE` du projet sont ignorées.
    pub project_trusted: bool,
}

impl SettingsStore {
    pub fn new(user_path: PathBuf, detected_preset: PerformancePreset) -> (Self, Option<PathBuf>) {
        let o = load_file(&user_path);
        (
            Self {
                user_path,
                project_path: None,
                user: o.values,
                project: None,
                detected_preset,
                project_trusted: false,
            },
            o.invalid_renamed_to,
        )
    }

    pub fn preset(&self) -> PerformancePreset {
        match self.user.get("performance.preset").and_then(|v| v.as_str()) {
            Some("desktop") => PerformancePreset::Desktop,
            Some("portable") => PerformancePreset::Portable,
            _ => self.detected_preset,
        }
    }

    pub fn defaults(&self) -> Map<String, Value> {
        defaults_for(self.preset())
    }

    pub fn effective(&self) -> Map<String, Value> {
        let mut m = self.defaults();
        for (k, v) in &self.user {
            m.insert(k.clone(), v.clone());
        }
        if let Some(p) = &self.project {
            for (k, v) in p {
                if allowed_in_project(k) && (self.project_trusted || !sensitive_in_project(k)) {
                    m.insert(k.clone(), v.clone());
                }
            }
        }
        // OLLAMA_HOST si le réglage est au défaut (3.6).
        if !self.user.contains_key("ai.ollamaHost")
            && let Ok(h) = std::env::var("OLLAMA_HOST")
            && !h.trim().is_empty()
        {
            let h = h.trim();
            let url = if h.starts_with("http://") || h.starts_with("https://") {
                h.to_string()
            } else {
                format!("http://{h}")
            };
            m.insert("ai.ollamaHost".into(), json!(url));
        }
        m
    }

    pub fn snapshot(&self) -> SettingsSnapshot {
        SettingsSnapshot {
            effective: self.effective(),
            defaults: self.defaults(),
            user: self.user.clone(),
            project: self.project.clone(),
        }
    }

    pub fn open_project(&mut self, project_settings: PathBuf) -> Option<PathBuf> {
        let o = load_file(&project_settings);
        let mut vals = o.values;
        vals.retain(|k, _| allowed_in_project(k));
        self.project = Some(vals);
        self.project_path = Some(project_settings);
        self.project_trusted = false;
        o.invalid_renamed_to
    }

    pub fn close_project(&mut self) {
        self.project = None;
        self.project_path = None;
        self.project_trusted = false;
    }

    /// Le fichier de réglages du projet définit une clé capable de faire exécuter des commandes
    /// (`compile.extraArgs` non vide, `compile.shellEscape` ou `compile.compileOnOpen` vrais) :
    /// raison de demander la confiance (`TrustReason::ProjectSettings`).
    pub fn project_requests_execution(&self) -> bool {
        let Some(p) = &self.project else {
            return false;
        };
        p.iter().any(|(k, v)| match k.as_str() {
            "compile.extraArgs" => v.as_array().is_some_and(|a| !a.is_empty()),
            "compile.shellEscape" | "compile.compileOnOpen" => v.as_bool() == Some(true),
            _ => false,
        })
    }

    /// Valide tout le patch puis l'applique (tout ou rien, SET-01).
    /// Renvoie la liste des clés modifiées par un changement de préréglage (SET-04).
    pub fn apply_patch(
        &mut self,
        scope: SettingsScope,
        patch: &Map<String, Value>,
    ) -> Result<Vec<String>, IpcError> {
        for (k, v) in patch {
            if scope == SettingsScope::Project && !allowed_in_project(k) {
                return Err(IpcError::new(
                    ErrorCode::InvalidArgument,
                    format!("Le réglage {k} ne peut pas être défini au niveau du projet."),
                )
                .with_details(json!({ "key": k })));
            }
            if scope == SettingsScope::Project
                && sensitive_in_project(k)
                && !v.is_null()
                && !self.project_trusted
            {
                return Err(IpcError::new(
                    ErrorCode::InvalidArgument,
                    format!(
                        "Le réglage {k} ne peut être défini au niveau du projet que dans un dossier approuvé."
                    ),
                )
                .with_details(json!({ "key": k })));
            }
            if !v.is_null()
                && let Err(msg) = validate(k, v)
            {
                return Err(IpcError::new(ErrorCode::InvalidArgument, msg)
                    .with_details(json!({ "key": k })));
            }
            if v.is_null() && schema::key(k).is_none() {
                return Err(IpcError::new(
                    ErrorCode::InvalidArgument,
                    format!("Réglage inconnu : {k}."),
                )
                .with_details(json!({ "key": k })));
            }
        }
        let before = self.effective();
        let old_preset = self.preset();
        let target = match scope {
            SettingsScope::User => &mut self.user,
            SettingsScope::Project => self.project.as_mut().ok_or_else(IpcError::no_project)?,
        };
        for (k, v) in patch {
            if v.is_null() {
                target.remove(k);
            } else {
                target.insert(k.clone(), v.clone());
            }
        }
        let path = match scope {
            SettingsScope::User => self.user_path.clone(),
            SettingsScope::Project => self.project_path.clone().ok_or_else(IpcError::no_project)?,
        };
        let vals = match scope {
            SettingsScope::User => self.user.clone(),
            SettingsScope::Project => self.project.clone().unwrap_or_default(),
        };
        save_file(&path, &vals)?;
        // Clés B/P effectivement modifiées par le changement de préréglage.
        let mut changed = Vec::new();
        if self.preset() != old_preset {
            let after = self.effective();
            for k in schema::preset_keys() {
                if before.get(k.name) != after.get(k.name) {
                    changed.push(k.name.to_string());
                }
            }
        }
        Ok(changed)
    }

    /// Recharge les fichiers après une modification externe. Vrai si quelque chose a changé.
    pub fn reload(&mut self) -> bool {
        let before = self.snapshot();
        self.user = load_file(&self.user_path).values;
        if let Some(p) = &self.project_path {
            let mut v = load_file(p).values;
            v.retain(|k, _| allowed_in_project(k));
            self.project = Some(v);
        }
        before != self.snapshot()
    }

    pub fn get_str(&self, key: &str) -> Option<String> {
        self.effective()
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::to_string)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, SettingsStore) {
        let d = tempfile::tempdir().unwrap();
        let (s, _) =
            SettingsStore::new(d.path().join("settings.json"), PerformancePreset::Portable);
        (d, s)
    }

    fn patch(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn merge_order_and_null_resets() {
        let (d, mut s) = store();
        s.apply_patch(
            SettingsScope::User,
            &patch(json!({"editor.tabSize": 4, "compile.debounceMs": 1200})),
        )
        .unwrap();
        s.open_project(d.path().join("proj/.cartouche/settings.json"));
        s.apply_patch(SettingsScope::Project, &patch(json!({"editor.tabSize": 8})))
            .unwrap();
        let e = s.effective();
        assert_eq!(e["editor.tabSize"], 8);
        assert_eq!(e["compile.debounceMs"], 1200);
        s.apply_patch(
            SettingsScope::Project,
            &patch(json!({"editor.tabSize": null})),
        )
        .unwrap();
        assert_eq!(s.effective()["editor.tabSize"], 4);
        // Persisté avec la version de schéma.
        let saved: Value =
            serde_json::from_slice(&std::fs::read(d.path().join("settings.json")).unwrap())
                .unwrap();
        assert_eq!(saved["$schemaVersion"], 1);
        assert_eq!(saved["editor.tabSize"], 4);
    }

    #[test]
    fn rejects_whole_patch() {
        let (_d, mut s) = store();
        let e = s
            .apply_patch(
                SettingsScope::User,
                &patch(json!({"editor.tabSize": 4, "editor.fontSize": 99})),
            )
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidArgument);
        assert_eq!(e.details.unwrap()["key"], "editor.fontSize");
        assert!(!s.user.contains_key("editor.tabSize"));
    }

    #[test]
    fn project_scope_rules() {
        let (d, mut s) = store();
        assert_eq!(
            s.apply_patch(
                SettingsScope::Project,
                &patch(json!({"compile.recipe": "directPdf"}))
            )
            .unwrap_err()
            .code,
            ErrorCode::NoProject
        );
        s.open_project(d.path().join("p/.cartouche/settings.json"));
        let e = s
            .apply_patch(
                SettingsScope::Project,
                &patch(json!({"appearance.theme": "dark"})),
            )
            .unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidArgument);
        s.apply_patch(
            SettingsScope::Project,
            &patch(json!({"compile.recipe": "directPdf", "files.exclude": []})),
        )
        .unwrap();
    }

    #[test]
    fn preset_switch_respects_explicit_values() {
        let (_d, mut s) = store();
        s.apply_patch(SettingsScope::User, &patch(json!({"ai.numCtx": 8192})))
            .unwrap();
        let changed = s
            .apply_patch(
                SettingsScope::User,
                &patch(json!({"performance.preset": "desktop"})),
            )
            .unwrap();
        let e = s.effective();
        assert_eq!(e["ai.numCtx"], 8192);
        assert_eq!(e["pdf.bitmapCachePages"], 20);
        assert_eq!(changed.len(), 4);
        assert!(!changed.contains(&"ai.numCtx".to_string()));
    }

    #[test]
    fn invalid_file_renamed() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        std::fs::write(&p, "{ pas du json").unwrap();
        let (s, renamed) = SettingsStore::new(p.clone(), PerformancePreset::Portable);
        assert!(s.user.is_empty());
        let r = renamed.unwrap();
        assert!(
            r.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("settings.invalid-")
        );
        assert!(!p.exists());
    }

    #[test]
    fn invalid_values_ignored_on_load() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        std::fs::write(
            &p,
            r#"{"$schemaVersion":1,"editor.fontSize":300,"editor.tabSize":3,"inconnu":1}"#,
        )
        .unwrap();
        let (s, _) = SettingsStore::new(p, PerformancePreset::Portable);
        assert_eq!(s.user.len(), 1);
        assert_eq!(s.effective()["editor.fontSize"], 13);
    }

    /// B-2 : un `.cartouche/settings.json` hostile ne change ni les options de compilation, ni
    /// shell-escape, ni la compilation à l'ouverture tant que le dossier n'est pas approuvé.
    #[test]
    fn sensitive_project_keys_need_trust() {
        let (d, mut s) = store();
        let f = d.path().join("p/.cartouche/settings.json");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(
            &f,
            r#"{"compile.extraArgs": ["-pdflatex=calc %O %S"], "compile.shellEscape": true,
                "compile.compileOnOpen": true, "editor.tabSize": 4}"#,
        )
        .unwrap();
        s.open_project(f);
        assert!(s.project_requests_execution());
        let e = s.effective();
        assert_eq!(e["compile.extraArgs"], json!([]));
        assert_eq!(e["compile.shellEscape"], false);
        assert_eq!(e["compile.compileOnOpen"], false);
        // Les clés sans risque s'appliquent.
        assert_eq!(e["editor.tabSize"], 4);
        // Écriture refusée tant que le dossier n'est pas approuvé ; suppression permise.
        let err = s
            .apply_patch(
                SettingsScope::Project,
                &patch(json!({"compile.extraArgs": ["-silent"]})),
            )
            .unwrap_err();
        assert_eq!(err.details.unwrap()["key"], "compile.extraArgs");
        s.apply_patch(
            SettingsScope::Project,
            &patch(json!({"compile.shellEscape": null})),
        )
        .unwrap();
        // Approuvé : les valeurs du projet s'appliquent.
        s.project_trusted = true;
        let e = s.effective();
        assert_eq!(e["compile.extraArgs"], json!(["-pdflatex=calc %O %S"]));
        assert_eq!(e["compile.compileOnOpen"], true);
        // Fermeture puis réouverture : retour au mode restreint.
        s.close_project();
        assert!(!s.project_trusted);
    }

    #[test]
    fn external_reload() {
        let (d, mut s) = store();
        assert!(!s.reload());
        std::fs::write(d.path().join("settings.json"), r#"{"editor.fontSize": 15}"#).unwrap();
        assert!(s.reload());
        assert_eq!(s.effective()["editor.fontSize"], 15);
    }
}
