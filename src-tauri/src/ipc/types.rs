// SPDX-License-Identifier: GPL-3.0-or-later
//! Types du contrat IPC (section 3.4.4), miroir de `src/ipc/types.rs`.
//!
//! Règles : `camelCase` partout ; un `T | null` de réponse est toujours
//! présent (`Option<T>` sérialisé `null`) ; un champ `?: T | null` de requête
//! est `#[serde(default)]`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use crate::ipc::error::{ErrorCode, IpcError};
pub use texmeta::magic::{BibProgram, MagicComments, TexProgram};
pub use texmeta::outline::{OutlineKind, OutlineNode};
pub use texmeta::root::RootReason;

pub type RelPath = String;
pub type AbsPath = String;

// ============ Communs ============

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileLoc {
    pub rel: Option<RelPath>,
    pub abs: AbsPath,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pos {
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryKind {
    File,
    Dir,
}

// ============ Application ============

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Platform {
    Windows,
    Linux,
    Macos,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub ipc_version: u32,
    pub platform: Platform,
    pub arch: String,
    pub config_dir: AbsPath,
    pub data_dir: AbsPath,
    pub log_dir: AbsPath,
    pub debug: bool,
    pub webview_version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentProject {
    pub path: AbsPath,
    pub name: String,
    pub opened_at_ms: i64,
    pub single_file: bool,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub app: AppInfo,
    pub settings: SettingsSnapshot,
    pub keybindings: KeybindingsFile,
    pub recent: Vec<RecentProject>,
    pub first_run: bool,
    pub open_request: Vec<AbsPath>,
    pub process_start_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetricMark {
    pub name: String,
    pub at_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetricsReport {
    pub marks: Vec<MetricMark>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileMetrics {
    pub last_duration_ms: Option<u64>,
    pub last_overhead_ms: Option<u64>,
    pub count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SynctexBackend {
    Native,
    Cli,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynctexMetrics {
    pub median_forward_ms: Option<f64>,
    pub median_inverse_ms: Option<f64>,
    pub backend: Option<SynctexBackend>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiMetrics {
    pub last_first_token_ms: Option<u64>,
    pub last_tokens_per_second: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryMetrics {
    pub core_rss_bytes: u64,
    pub webview_rss_bytes: Option<u64>,
    pub pty_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetricsSnapshot {
    pub process_start_at_ms: i64,
    pub marks: Vec<MetricMark>,
    pub compile: CompileMetrics,
    pub synctex: SynctexMetrics,
    pub ai: AiMetrics,
    pub memory: MemoryMetrics,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotificationLevel {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotificationSource {
    Compile,
    Tex,
    Ollama,
    Pty,
    Project,
    App,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationAction {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppNotification {
    pub id: String,
    pub level: NotificationLevel,
    pub source: NotificationSource,
    pub message: String,
    pub detail: Option<String>,
    pub actions: Vec<NotificationAction>,
    pub sticky: bool,
    pub progress: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRequestEvent {
    pub paths: Vec<AbsPath>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerEvent {
    pub on_battery: bool,
    pub power_saver: bool,
}

// ============ Système et environnement ============

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyboardFamily {
    AzertyFr,
    QwertyUs,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyboardLayoutInfo {
    pub klid: Option<String>,
    pub family: KeyboardFamily,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    pub dedicated_vram_bytes: u64,
    pub integrated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PerformancePreset {
    Portable,
    Desktop,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareInfo {
    pub ram_bytes: u64,
    pub cpu_logical: u32,
    pub gpus: Vec<GpuInfo>,
    pub on_battery: bool,
    pub power_saver: bool,
    pub recommended_preset: PerformancePreset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TexTool {
    Latexmk,
    Pdflatex,
    Xelatex,
    Lualatex,
    Biber,
    Bibtex,
    Makeindex,
    Synctex,
    Kpsewhich,
    Tectonic,
    Perl,
    Initexmf,
}

impl TexTool {
    pub const ALL: [TexTool; 12] = [
        TexTool::Latexmk,
        TexTool::Pdflatex,
        TexTool::Xelatex,
        TexTool::Lualatex,
        TexTool::Biber,
        TexTool::Bibtex,
        TexTool::Makeindex,
        TexTool::Synctex,
        TexTool::Kpsewhich,
        TexTool::Tectonic,
        TexTool::Perl,
        TexTool::Initexmf,
    ];
    pub fn exe_name(self) -> &'static str {
        match self {
            TexTool::Latexmk => "latexmk",
            TexTool::Pdflatex => "pdflatex",
            TexTool::Xelatex => "xelatex",
            TexTool::Lualatex => "lualatex",
            TexTool::Biber => "biber",
            TexTool::Bibtex => "bibtex",
            TexTool::Makeindex => "makeindex",
            TexTool::Synctex => "synctex",
            TexTool::Kpsewhich => "kpsewhich",
            TexTool::Tectonic => "tectonic",
            TexTool::Perl => "perl",
            TexTool::Initexmf => "initexmf",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MiktexAutoInstall {
    Yes,
    No,
    Ask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TexDistributionKind {
    Texlive,
    Miktex,
    TectonicOnly,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TexDistribution {
    pub kind: TexDistributionKind,
    pub year: Option<u32>,
    pub version: Option<String>,
    pub bin_dir: Option<AbsPath>,
    pub tools: BTreeMap<TexTool, AbsPath>,
    pub perl_usable: bool,
    pub miktex_auto_install: Option<MiktexAutoInstall>,
    pub tectonic_version: Option<String>,
}

impl TexDistribution {
    pub fn none() -> Self {
        Self {
            kind: TexDistributionKind::None,
            year: None,
            version: None,
            bin_dir: None,
            tools: BTreeMap::new(),
            perl_usable: false,
            miktex_auto_install: None,
            tectonic_version: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnvComponentId {
    TexDistribution,
    Latexmk,
    Perl,
    Engines,
    Biber,
    Synctex,
    Tectonic,
    Ollama,
    Claude,
    Codex,
    Git,
    Pwsh,
    Hardware,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnvState {
    Checking,
    Found,
    Missing,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnvCommand {
    TectonicDownload,
    OllamaStart,
    MiktexAutoInstall,
    SetTexPath,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum EnvAction {
    Link { label: String, url: String },
    Command { label: String, command: EnvCommand },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvItem {
    pub id: EnvComponentId,
    pub state: EnvState,
    pub label: String,
    pub version: Option<String>,
    pub path: Option<AbsPath>,
    pub detail: Option<String>,
    pub actions: Vec<EnvAction>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvReport {
    pub items: Vec<EnvItem>,
    pub tex: TexDistribution,
    pub hardware: HardwareInfo,
    pub detected_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TectonicInstall {
    pub path: AbsPath,
    pub version: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgressEvent {
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
}

// ============ Réglages ============

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SettingsScope {
    User,
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecipeId {
    LatexmkPdf,
    LatexmkXe,
    LatexmkLua,
    DirectPdf,
    DirectXe,
    DirectLua,
    Tectonic,
}

impl RecipeId {
    pub const ALL: [RecipeId; 7] = [
        RecipeId::LatexmkPdf,
        RecipeId::LatexmkXe,
        RecipeId::LatexmkLua,
        RecipeId::DirectPdf,
        RecipeId::DirectXe,
        RecipeId::DirectLua,
        RecipeId::Tectonic,
    ];
    pub fn as_str(self) -> &'static str {
        match self {
            RecipeId::LatexmkPdf => "latexmkPdf",
            RecipeId::LatexmkXe => "latexmkXe",
            RecipeId::LatexmkLua => "latexmkLua",
            RecipeId::DirectPdf => "directPdf",
            RecipeId::DirectXe => "directXe",
            RecipeId::DirectLua => "directLua",
            RecipeId::Tectonic => "tectonic",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.as_str() == s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProfileCwd {
    ProjectDir,
    RootDocDir,
    Home,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSubmenu {
    pub label: String,
    pub args: Vec<String>,
}

/// Profil de terminal tel que stocké dans `terminal.profiles`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalProfileConfig {
    pub id: String,
    pub label: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default = "default_cwd")]
    pub cwd: ProfileCwd,
    #[serde(default)]
    pub submenu: Vec<ProfileSubmenu>,
}

fn default_cwd() -> ProfileCwd {
    ProfileCwd::ProjectDir
}

/// `Settings` : objet plat à clés pointées (voir `settings::schema`).
pub type Settings = serde_json::Map<String, Value>;
/// `SettingsPatch` : sous-ensemble de clés, `null` = retour au défaut.
pub type SettingsPatch = serde_json::Map<String, Value>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSnapshot {
    pub effective: Settings,
    pub defaults: Settings,
    pub user: SettingsPatch,
    pub project: Option<SettingsPatch>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyScope {
    Global,
    Editor,
    Pdf,
    Terminal,
    Chat,
    List,
    Diff,
    Completion,
    Outline,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeybindingOverride {
    pub command: String,
    pub key: Option<String>,
    pub when: Option<KeyScope>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyboardProfile {
    Texstudio,
    Vscode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeybindingsFile {
    pub version: u32,
    pub profile: KeyboardProfile,
    pub overrides: Vec<KeybindingOverride>,
}

impl Default for KeybindingsFile {
    fn default() -> Self {
        Self {
            version: 1,
            profile: KeyboardProfile::Texstudio,
            overrides: vec![],
        }
    }
}

// ============ Projet ============

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrustState {
    Trusted,
    Restricted,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrustReason {
    Latexmkrc,
    ShellEscape,
    /// `.cartouche/settings.json` définit `compile.extraArgs`, `compile.shellEscape` ou
    /// `compile.compileOnOpen` (B-2 de la revue).
    ProjectSettings,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RootInfo {
    pub root_rel: Option<RelPath>,
    pub reason: RootReason,
    pub candidates: Vec<RelPath>,
    pub magic: MagicComments,
    pub recipe: RecipeId,
    pub recipe_from_magic: bool,
    pub includes: Vec<RelPath>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub root_dir: AbsPath,
    pub name: String,
    pub single_file: bool,
    pub trust: TrustState,
    pub trust_reasons: Vec<TrustReason>,
    pub root: RootInfo,
    pub has_tex_files: bool,
    pub out_dir: RelPath,
    pub pdf_up_to_date: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileRole {
    Tex,
    Bib,
    Sty,
    Cls,
    Image,
    Pdf,
    Aux,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsEntry {
    pub rel: RelPath,
    pub kind: EntryKind,
    pub size_bytes: u64,
    pub mtime_ms: i64,
    pub role: FileRole,
    pub excluded: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileTreeSnapshot {
    pub entries: Vec<FsEntry>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FsChangeKind {
    Created,
    Modified,
    Removed,
    Renamed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsChange {
    pub rel: RelPath,
    pub kind: FsChangeKind,
    pub from_rel: Option<RelPath>,
    pub entry_kind: EntryKind,
    pub external: bool,
    pub hash: Option<String>,
    pub mtime_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsChangedEvent {
    pub changes: Vec<FsChange>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outline {
    pub root_rel: Option<RelPath>,
    pub nodes: Vec<OutlineNode>,
    pub generated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BufferReport {
    pub rel: RelPath,
    pub version: u64,
    pub dirty: bool,
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PosRange {
    pub from: Pos,
    pub to: Pos,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionReport {
    pub rel: RelPath,
    pub ranges: Vec<PosRange>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorStateReport {
    #[serde(default)]
    pub active_rel: Option<RelPath>,
    pub buffers: Vec<BufferReport>,
    #[serde(default)]
    pub selection: Option<SelectionReport>,
}

// ============ Recherche ============

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SearchScope {
    Project,
    OpenFiles,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchReq {
    pub query: String,
    pub is_regex: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub scope: SearchScope,
    #[serde(default)]
    pub open_rels: Vec<RelPath>,
    #[serde(default)]
    pub include_globs: Vec<String>,
    #[serde(default)]
    pub exclude_globs: Vec<String>,
    pub max_results: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchMatch {
    pub line: u32,
    pub column: u32,
    pub length: u32,
    pub preview: String,
    pub preview_column: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResultsEvent {
    pub job_id: String,
    pub rel: RelPath,
    pub matches: Vec<SearchMatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchDoneEvent {
    pub job_id: String,
    pub total_matches: u32,
    pub total_files: u32,
    pub truncated: bool,
    pub duration_ms: u64,
    pub error: Option<IpcError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceReq {
    pub search: SearchReq,
    pub replacement: String,
    pub rels: Vec<RelPath>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceFailure {
    pub rel: RelPath,
    pub error: IpcError,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceResult {
    pub files_changed: u32,
    pub replacements: u32,
    pub failed: Vec<ReplaceFailure>,
}

// ============ Fichiers ============

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextEncoding {
    #[serde(rename = "utf-8")]
    Utf8,
    #[serde(rename = "utf-8-bom")]
    Utf8Bom,
    #[serde(rename = "utf-16le")]
    Utf16Le,
    #[serde(rename = "windows-1252")]
    Windows1252,
    #[serde(rename = "iso-8859-1")]
    Iso8859_1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Eol {
    Lf,
    Crlf,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    pub rel: RelPath,
    pub text: String,
    pub encoding: TextEncoding,
    pub eol: Eol,
    pub mixed_eol: bool,
    pub hash: String,
    pub mtime_ms: i64,
    pub size_bytes: u64,
    pub read_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteFileReq {
    pub rel: RelPath,
    pub text: String,
    pub encoding: TextEncoding,
    pub eol: Eol,
    #[serde(default)]
    pub expected_hash: Option<String>,
    #[serde(default)]
    pub force: bool,
    #[serde(default)]
    pub create: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteResult {
    pub hash: String,
    pub mtime_ms: i64,
    pub size_bytes: u64,
}

// ============ Compilation, journal, PDF ============

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecipeEngine {
    Pdflatex,
    Xelatex,
    Lualatex,
    XetexTectonic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipe {
    pub id: RecipeId,
    pub label: String,
    pub engine: RecipeEngine,
    pub available: bool,
    pub unavailable_reason: Option<String>,
    pub command_preview: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompileKind {
    Build,
    Bibliography,
    Clean,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompileTrigger {
    Manual,
    ManualNoView,
    Save,
    Idle,
    External,
    Open,
    Api,
}

impl CompileTrigger {
    pub fn is_manual(self) -> bool {
        matches!(self, CompileTrigger::Manual | CompileTrigger::ManualNoView)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileStartReq {
    pub kind: CompileKind,
    pub trigger: CompileTrigger,
    #[serde(default)]
    pub recipe: Option<RecipeId>,
    #[serde(default)]
    pub root_rel: Option<RelPath>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompileAckState {
    Started,
    Queued,
    WaitingQuiet,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileAck {
    pub job_id: String,
    pub state: CompileAckState,
    pub replaced_job_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileStartedEvent {
    pub job_id: String,
    pub kind: CompileKind,
    pub trigger: CompileTrigger,
    pub recipe: RecipeId,
    pub root_rel: RelPath,
    pub command_line: String,
    pub started_at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompilePhase {
    Starting,
    Latex,
    Bibtex,
    Biber,
    Makeindex,
    Tectonic,
    Finishing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileProgressEvent {
    pub job_id: String,
    pub phase: CompilePhase,
    pub pass: Option<u32>,
    pub elapsed_ms: u64,
    pub last_line: Option<String>,
    pub installing_package: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutputStream {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileOutputEvent {
    pub job_id: String,
    pub stream: OutputStream,
    pub chunk: String,
}

pub use texlog::{DiagnosticCode, EntrySource as DiagnosticSource, Severity};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub id: String,
    pub severity: Severity,
    pub code: DiagnosticCode,
    pub file: Option<FileLoc>,
    pub line: Option<u32>,
    pub end_line: Option<u32>,
    pub message: String,
    pub detail: Option<String>,
    pub command: Option<String>,
    pub package: Option<String>,
    pub log_line: u32,
    pub raw: String,
    pub source: DiagnosticSource,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticCounts {
    pub errors: u32,
    pub warnings: u32,
    pub bad_boxes: u32,
    pub infos: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfDocumentRef {
    pub build_id: String,
    pub url: String,
    pub pdf_abs: AbsPath,
    pub size_bytes: u64,
    pub mtime_ms: i64,
    pub stale: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompileStatusKind {
    Success,
    Failure,
    Cancelled,
    Stalled,
    SpawnError,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileResult {
    pub job_id: String,
    pub kind: CompileKind,
    pub trigger: CompileTrigger,
    pub recipe: RecipeId,
    pub root_rel: RelPath,
    pub status: CompileStatusKind,
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    pub finished_at_ms: i64,
    pub diagnostics: Vec<Diagnostic>,
    pub counts: DiagnosticCounts,
    pub pdf: Option<PdfDocumentRef>,
    pub synctex: bool,
    pub log_abs: Option<AbsPath>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueuedCompile {
    pub kind: CompileKind,
    pub trigger: CompileTrigger,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileStatus {
    pub running: Option<CompileStartedEvent>,
    pub queued: Option<QueuedCompile>,
    pub last: Option<CompileResult>,
    pub last_success_pdf: Option<PdfDocumentRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PackageInstallState {
    Installing,
    Installed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageInstallEvent {
    pub job_id: String,
    pub package: String,
    pub state: PackageInstallState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogText {
    pub job_id: String,
    pub text: String,
    pub truncated: bool,
}

// ============ SyncTeX ============

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfRect {
    pub page: u32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncForwardReq {
    pub rel: RelPath,
    pub line: u32,
    #[serde(default)]
    pub column: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncForwardResult {
    pub build_id: String,
    pub rects: Vec<PdfRect>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncInverseReq {
    pub build_id: String,
    pub page: u32,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub word_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncInverseResult {
    pub file: FileLoc,
    pub line: u32,
    pub column: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynctexStatus {
    pub available: bool,
    pub backend: Option<SynctexBackend>,
    pub build_id: Option<String>,
    pub median_query_ms: Option<f64>,
    pub reason: Option<String>,
}

// ============ Terminal ============

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalProfile {
    pub id: String,
    pub label: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub cwd: ProfileCwd,
    pub submenu: Vec<ProfileSubmenu>,
    pub builtin: bool,
    pub available: bool,
    pub resolved_exe: Option<AbsPath>,
    pub unavailable_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PtySpawnReq {
    pub profile_id: String,
    pub cols: u16,
    pub rows: u16,
    #[serde(default)]
    pub args_override: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PtySession {
    pub session_id: String,
    pub profile_id: String,
    pub title: String,
    pub pid: u32,
    pub cwd: AbsPath,
    pub exe: AbsPath,
    pub started_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PtyAttachResult {
    pub session: PtySession,
    pub backlog: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PtyExitEvent {
    pub session_id: String,
    pub exit_code: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PtyForeground {
    pub running: bool,
    pub name: Option<String>,
    pub pid: Option<u32>,
}

// ============ Ollama et assistant ============

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OllamaState {
    Online,
    Offline,
    Starting,
    NotInstalled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedModel {
    pub name: String,
    pub size_bytes: u64,
    pub size_vram_bytes: u64,
    pub expires_at_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OllamaStatus {
    pub state: OllamaState,
    pub host: String,
    pub version: Option<String>,
    pub binary_path: Option<AbsPath>,
    pub loaded: Vec<LoadedModel>,
    pub checked_at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelRole {
    Chat,
    Fim,
    Embedding,
    Vision,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub name: String,
    pub digest: String,
    pub size_bytes: u64,
    pub family: Option<String>,
    pub parameter_size: Option<String>,
    pub quantization: Option<String>,
    pub capabilities: Vec<String>,
    pub roles: Vec<ModelRole>,
    pub context_length: Option<u64>,
    pub loaded: bool,
    pub modified_at_ms: i64,
}

/// Fournisseur d'IA tel que présenté à l'interface (Palier 1b). La clé API n'y
/// figure jamais : `hasKey` indique seulement sa présence dans le trousseau.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: String,
    pub kind: crate::provider::ProviderKind,
    pub label: String,
    pub base_url: String,
    pub enabled: bool,
    pub default_model: Option<String>,
    /// Envoi de données hors de la machine (sert au garde-fou d'egress).
    pub is_remote: bool,
    /// Une clé API est enregistrée dans le trousseau pour ce fournisseur.
    pub has_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullProgressEvent {
    pub pull_id: String,
    pub model: String,
    pub status: String,
    pub completed_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullDoneEvent {
    pub pull_id: String,
    pub model: String,
    pub ok: bool,
    pub error: Option<IpcError>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChatRole {
    System,
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub role: ChatRole,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatOptions {
    pub num_ctx: u32,
    pub temperature: f64,
    #[serde(default)]
    pub top_p: Option<f64>,
    #[serde(default)]
    pub num_predict: Option<i64>,
    #[serde(default)]
    pub seed: Option<i64>,
    #[serde(default)]
    pub stop: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatStartReq {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub options: ChatOptions,
    #[serde(default)]
    pub keep_alive: Option<String>,
    #[serde(default)]
    pub format: Option<Value>,
    #[serde(default)]
    pub think: Option<bool>,
    /// Fournisseur cible (Palier 1b). Absent ou `"ollama"` => chemin Ollama local ;
    /// sinon routage vers le fournisseur distant d'`id` correspondant.
    #[serde(default)]
    pub provider_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatStats {
    pub prompt_tokens: u64,
    pub eval_tokens: u64,
    pub load_ms: u64,
    pub prompt_eval_ms: u64,
    pub eval_ms: u64,
    pub total_ms: u64,
    pub first_token_ms: Option<u64>,
    pub tokens_per_second: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ChatStreamEvent {
    Loading {
        model: String,
        size_bytes: Option<u64>,
    },
    Delta {
        content: String,
        thinking: Option<String>,
    },
    Done {
        stats: ChatStats,
        done_reason: Option<String>,
    },
    Error {
        error: IpcError,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContextChipKind {
    File,
    Selection,
    Errors,
    Preamble,
    ExtraFile,
    Kb,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextChip {
    pub kind: ContextChipKind,
    pub label: String,
    pub rel: Option<RelPath>,
    pub from_line: Option<u32>,
    pub to_line: Option<u32>,
    pub chars: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatTurnRecord {
    pub id: String,
    pub role: ChatRole,
    pub content: String,
    pub model: Option<String>,
    pub at_ms: i64,
    pub chips: Vec<ContextChip>,
    pub stats: Option<ChatStats>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationMeta {
    pub id: String,
    pub title: String,
    pub model: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub turn_count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub meta: ConversationMeta,
    pub turns: Vec<ChatTurnRecord>,
}

// ============ Requêtes auxiliaires (3.4.5) ============

macro_rules! req {
    ($name:ident { $($(#[$m:meta])* $f:ident : $t:ty),* $(,)? }) => {
        #[derive(Debug, Clone, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct $name { $($(#[$m])* pub $f: $t),* }
    };
}

req!(PathReq { path: AbsPath });
req!(RelReq { rel: RelPath });
req!(RelOptReq { #[serde(default)] rel: Option<RelPath> });
req!(JobIdReq { job_id: String });
req!(JobIdRes { job_id: String });
req!(SessionIdReq { session_id: String });
req!(IdReq { id: String });
req!(PullIdReq { pull_id: String });
req!(PullIdRes { pull_id: String });
req!(RequestIdReq { request_id: String });
req!(RequestIdRes { request_id: String });
req!(ProviderUpsertReq {
    id: String,
    kind: crate::provider::ProviderKind,
    label: String,
    base_url: String,
    enabled: bool,
    #[serde(default)]
    default_model: Option<String>
});
req!(ProviderSetKeyReq {
    id: String,
    key: String
});
req!(EnvDetectReq {
    #[serde(default)]
    force: bool
});
req!(OllamaStatusReq {
    #[serde(default)]
    probe: bool
});
req!(OllamaPullReq { model: String });
req!(CompileLogReadReq { #[serde(default)] job_id: Option<String> });
req!(PdfOpenExistingReq { #[serde(default)] root_rel: Option<RelPath> });
req!(FsReadFileReq { rel: RelPath, #[serde(default)] encoding: Option<TextEncoding> });
req!(FsCreateReq {
    rel: RelPath,
    kind: EntryKind
});
req!(FsRenameReq {
    from_rel: RelPath,
    to_rel: RelPath
});
req!(PtyWriteReq {
    session_id: String,
    data: String
});
req!(PtyResizeReq {
    session_id: String,
    cols: u16,
    rows: u16
});
req!(ProjectSetTrustReq { trusted: bool });
req!(SettingsSetReq { scope: SettingsScope, patch: serde_json::Map<String, Value> });
req!(TexMiktexSetAutoinstallReq {
    mode: MiktexAutoInstall
});
req!(ChatCreateReq { title: String, #[serde(default)] model: Option<String> });
req!(ChatAppendReq { id: String, turns: Vec<ChatTurnRecord> });
req!(AppNotifyActionReq {
    id: String,
    action_id: String
});

// ============ Base de connaissances (Palier 2) ============

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KbSearchMode {
    /// Plein texte (FTS5, BM25). Toujours disponible.
    Fts,
    /// Hybride FTS5 + vectoriel (RRF). Retombe sur FTS5 seul tant que l'app
    /// n'envoie pas d'embedding de requête (branché au Palier 2 tranche E).
    Hybrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KbSourceKind {
    Cwl,
    Sty,
    PackageDoc,
    Dependency,
}

impl KbSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cwl => "cwl",
            Self::Sty => "sty",
            Self::PackageDoc => "package_doc",
            Self::Dependency => "dependency",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KbSearchHit {
    pub doc_id: i64,
    pub source_kind: String,
    pub source_path: String,
    pub title: Option<String>,
    pub snippet: String,
    pub score: f32,
    pub meta: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KbIngestionSummary {
    pub added: u64,
    pub updated: u64,
    pub skipped_same: u64,
    pub errors: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KbSourceCount {
    pub kind: String,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KbStatsInfo {
    pub documents: u64,
    pub bytes_total: u64,
    pub by_source_kind: Vec<KbSourceCount>,
}

req!(KbSearchReq {
    query: String,
    limit: u32,
    mode: KbSearchMode
});
req!(KbIngestFolderReq {
    root: AbsPath,
    source_kind: KbSourceKind
});
req!(KbEmbedPendingReq { batch: u32 });

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KbEmbedPendingRes {
    pub processed: u32,
}

/// Horodatage courant en millisecondes Unix.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
