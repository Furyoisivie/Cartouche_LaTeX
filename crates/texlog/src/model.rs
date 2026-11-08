// SPDX-License-Identifier: GPL-3.0-or-later
//! Types publics du parseur. Les noms sérialisés suivent le contrat IPC
//! (`Severity`, `DiagnosticCode`, `Diagnostic.source` de la section 3.4.4).

use serde::{Deserialize, Serialize};

/// Sévérité d'une entrée (TS : `Severity`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    Error,
    Warning,
    Badbox,
    Info,
}

/// Code de diagnostic (TS : `DiagnosticCode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiagnosticCode {
    UndefinedControlSequence,
    MissingFile,
    MissingDollar,
    RunawayArgument,
    UnknownEnvironment,
    BeginEndMismatch,
    UndefinedReference,
    UndefinedCitation,
    MultiplyDefinedLabel,
    RerunNeeded,
    OverfullHbox,
    UnderfullHbox,
    OverfullVbox,
    UnderfullVbox,
    FontWarning,
    PackageError,
    PackageWarning,
    ClassError,
    ClassWarning,
    LatexError,
    LatexWarning,
    BibError,
    BibWarning,
    EmergencyStop,
    Fatal,
    Other,
}

/// Outil à l'origine de l'entrée (TS : `Diagnostic.source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntrySource {
    Latex,
    Latexmk,
    Bibtex,
    Biber,
    Makeindex,
    Tectonic,
}

/// Nature du texte analysé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LogKind {
    /// Fichier `.log` d'un moteur TeX (pdfTeX, XeTeX, LuaTeX).
    Tex,
    /// Sortie standard et d'erreur de latexmk (peut contenir la sortie du moteur).
    LatexmkOutput,
    /// Fichier `.blg` de BibTeX.
    BibtexBlg,
    /// Fichier `.blg` de Biber.
    BiberBlg,
    /// Fichier `.ilg` de makeindex.
    MakeindexIlg,
    /// Sortie de `tectonic` (stderr).
    TectonicOutput,
}

/// Paramètres d'analyse.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogContext {
    pub kind: LogKind,
    /// Largeur de coupure des lignes en plus de 79 (ex. 1000 si `max_print_line=1000`).
    pub max_print_line: Option<usize>,
}

impl LogContext {
    pub fn tex() -> Self {
        Self {
            kind: LogKind::Tex,
            max_print_line: Some(1000),
        }
    }
    pub fn of(kind: LogKind) -> Self {
        Self {
            kind,
            max_print_line: Some(1000),
        }
    }
}

impl Default for LogContext {
    fn default() -> Self {
        Self::tex()
    }
}

/// Une entrée de journal, avant résolution des chemins par l'application.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub severity: Severity,
    pub code: DiagnosticCode,
    /// Chemin tel qu'écrit dans le journal, normalisé (`/`, sans `./` ni guillemets).
    pub file: Option<String>,
    pub line: Option<u32>,
    pub end_line: Option<u32>,
    pub message: String,
    pub detail: Option<String>,
    pub command: Option<String>,
    pub package: Option<String>,
    /// Ligne physique (1-based) du journal où commence l'entrée.
    pub log_line: u32,
    pub raw: String,
    pub source: EntrySource,
}

/// Résultat de l'analyse d'un journal.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedLog {
    pub entries: Vec<LogEntry>,
    /// `Rerun to get ...`, `Label(s) may have changed`.
    pub rerun_needed: bool,
    /// `Please (re)run Biber/BibTeX`.
    pub bib_rerun_needed: bool,
    /// `Output written on <fichier> (<n> pages, ...)`.
    pub output_file: Option<String>,
    pub pages: Option<u32>,
    /// `Emergency stop` ou `Fatal error occurred`.
    pub fatal: bool,
    /// Fichiers introuvables mentionnés (`File 'x.sty' not found`).
    pub missing_files: Vec<String>,
}

impl ParsedLog {
    pub fn count(&self, sev: Severity) -> usize {
        self.entries.iter().filter(|e| e.severity == sev).count()
    }
}
