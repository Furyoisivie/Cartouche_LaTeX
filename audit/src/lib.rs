// SPDX-License-Identifier: GPL-3.0-or-later
//! Harnais multi-agents d'audit (Palier 3, tranche A).
//!
//! Garanties :
//! - externe au binaire Cartouche : aucune dépendance Tauri, pas d'IPC,
//! - niveaux 1 à 3 (passif, approfondi, proposition), jamais d'application
//!   automatique (Palier 4),
//! - outil déterministe d'abord (chaque agent s'appuie sur une sortie d'outil
//!   vérifiable avant tout raisonnement LLM),
//! - aucune correction n'est validée tant qu'une vérification technique
//!   indépendante (autre outil ou autre agent) n'a pas confirmé.
//!
//! Ce fichier pose les contrats. Les agents et l'orchestrateur sont dans
//! `agents/` et `orchestrator.rs`.

pub mod agents;
pub mod llm;
pub mod orchestrator;
pub mod report;
pub mod runner;
pub mod trace;
pub mod verify;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AuditError {
    #[error("E/S : {0}")]
    Io(#[from] std::io::Error),
    #[error("sérialisation : {0}")]
    Serde(#[from] serde_json::Error),
    #[error("configuration invalide : {0}")]
    Config(String),
}

pub type Result<T> = std::result::Result<T, AuditError>;

/// Niveau d'audit. N1 passif (outils bruts), N2 approfondi (LLM pour
/// expliquer, détection de contradictions), N3 propose un diff avec sa
/// vérification indépendante. N4/N5 sont réservés au Palier 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Passive,   // N1
    DeepMulti, // N2
    Propose,   // N3
}

impl Level {
    pub fn from_u8(n: u8) -> Option<Self> {
        match n {
            1 => Some(Self::Passive),
            2 => Some(Self::DeepMulti),
            3 => Some(Self::Propose),
            _ => None,
        }
    }
    pub fn as_u8(self) -> u8 {
        match self {
            Self::Passive => 1,
            Self::DeepMulti => 2,
            Self::Propose => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Ord, PartialOrd)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    Info,
    Warning,
    Error,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileLoc {
    pub rel: String,
    pub line: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// Identifiant stable : `<agent>/<outil>/<clef>`.
    pub id: String,
    pub severity: Severity,
    /// `security`, `quality`, `performance`, `dependency`.
    pub category: String,
    pub summary: String,
    pub detail: String,
    pub source_tool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<FileLoc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolOutput {
    pub command: String,
    pub exit_code: Option<i32>,
    /// Horodatage ISO-8601 UTC.
    pub started_at: String,
    pub duration_ms: u64,
    /// Chemin relatif au `trace_dir` où stdout+stderr sont archivés.
    pub archive_rel: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentReport {
    pub agent: String,
    pub findings: Vec<Finding>,
    pub tool_outputs: Vec<ToolOutput>,
    /// Résumé LLM au N2+ ; `None` au N1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
    /// Horodatage ISO-8601 UTC du démarrage de l'agent.
    #[serde(default)]
    pub started_at: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Verification {
    /// Commande qui doit sortir en code 0 pour que la proposition soit validée.
    CommandExit { command: String, args: Vec<String> },
    /// Un autre agent qui doit ne pas remonter de finding contradictoire.
    AgentCrossCheck { agent: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub finding_id: String,
    pub rationale: String,
    /// Patch unifié. **Jamais appliqué ici** ; seule la vérification
    /// l'exécute dans un dossier temporaire au N3+.
    pub diff: String,
    pub verification: Verification,
    pub confidence: f32,
    /// Résultat de la vérification indépendante. `None` tant qu'elle n'a pas
    /// tourné ; `false` si elle a échoué (proposition rejetée).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
    /// Motif de rejet quand `verified == Some(false)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejection_reason: Option<String>,
}

/// Contexte passé aux agents. `kb_path` est optionnel (Palier 2) ;
/// `llm` est optionnel (N2+ et si Ollama est disponible).
#[derive(Debug, Clone)]
pub struct AuditContext {
    pub repo: PathBuf,
    pub level: Level,
    pub trace_dir: PathBuf,
    pub kb_path: Option<PathBuf>,
    pub llm: Option<LlmConfig>,
}

#[derive(Debug, Clone)]
pub struct LlmConfig {
    pub host: String,
    pub model: String,
}

/// Trait implémenté par chaque agent (sécurité, qualité, performance,
/// dépendances).
pub trait Agent: Send + Sync {
    /// Nom stable, utilisé dans les rapports et dans le dossier de trace.
    fn name(&self) -> &str;

    /// Outils déterministes d'abord. Jamais d'appel LLM ici.
    fn run_level_1(&self, ctx: &AuditContext) -> AgentReport;

    /// N2 : enrichit un rapport existant (raisonnement LLM facultatif).
    fn refine_level_2(&self, prev: AgentReport, _ctx: &AuditContext) -> AgentReport {
        prev
    }

    /// N3 : propose des diffs assortis d'une vérification indépendante. Les
    /// propositions dont la vérification échoue sont marquées rejetées par
    /// l'orchestrateur (elles ne sont pas filtrées ici).
    fn propose_level_3(&self, _prev: &AgentReport, _ctx: &AuditContext) -> Vec<Proposal> {
        Vec::new()
    }
}
