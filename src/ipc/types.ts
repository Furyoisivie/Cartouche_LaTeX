// SPDX-License-Identifier: GPL-3.0-or-later
// Copie exacte de la section 3.4.4 du cahier des charges (contrat IPC v1). Fichier partagé : ne pas modifier hors protocole 8.4.

// ============ Communs ============
export type RelPath = string;
export type AbsPath = string;
export interface FileLoc { rel: RelPath | null; abs: AbsPath; }   // rel null si hors projet
export interface Pos { line: number; column: number; }            // line 1-based, column 0-based UTF-16
export type EntryKind = 'file' | 'dir';

export type ErrorCode =
  | 'noProject' | 'notFound' | 'exists' | 'outsideProject' | 'conflict' | 'io' | 'encoding'
  | 'binary' | 'tooLarge' | 'invalidArgument' | 'busy' | 'unavailable' | 'cancelled' | 'timeout'
  | 'spawnFailed' | 'network' | 'integrity' | 'ollamaOffline' | 'modelNotFound' | 'stale'
  | 'restricted' | 'internal';
export interface IpcError { code: ErrorCode; message: string; details: unknown | null; }
// details pour 'conflict' : { diskHash: string; diskMtimeMs: number }
// details pour 'encoding' (écriture) : { line: number; column: number; char: string }

// ============ Application ============
export interface AppInfo {
  version: string; ipcVersion: 1; platform: 'windows' | 'linux' | 'macos'; arch: string;
  configDir: AbsPath; dataDir: AbsPath; logDir: AbsPath; debug: boolean; webviewVersion: string | null;
}
export interface RecentProject { path: AbsPath; name: string; openedAtMs: number; singleFile: boolean; exists: boolean; }
export interface Bootstrap {
  app: AppInfo; settings: SettingsSnapshot; keybindings: KeybindingsFile; recent: RecentProject[];
  firstRun: boolean; openRequest: AbsPath[]; processStartAtMs: number;
}
export interface MetricMark { name: string; atMs: number; }        // atMs = performance.timeOrigin + performance.now()
export interface MetricsReport { marks: MetricMark[]; }
export interface MetricsSnapshot {
  processStartAtMs: number; marks: MetricMark[];
  compile: { lastDurationMs: number | null; lastOverheadMs: number | null; count: number };
  synctex: { medianForwardMs: number | null; medianInverseMs: number | null; backend: 'native' | 'cli' | null };
  ai: { lastFirstTokenMs: number | null; lastTokensPerSecond: number | null };
  memory: { coreRssBytes: number; webviewRssBytes: number | null; ptyCount: number };
}
export type NotificationLevel = 'info' | 'success' | 'warning' | 'error';
export interface AppNotification {
  id: string; level: NotificationLevel; source: 'compile' | 'tex' | 'ollama' | 'pty' | 'project' | 'app';
  message: string; detail: string | null; actions: { id: string; label: string }[];
  sticky: boolean; progress: number | null;               // 0..1, null = pas de progression
}
export interface OpenRequestEvent { paths: AbsPath[]; }
export interface PowerEvent { onBattery: boolean; powerSaver: boolean; }

// ============ Système et environnement ============
export interface KeyboardLayoutInfo { klid: string | null; family: 'azertyFr' | 'qwertyUs' | 'other'; }
export interface GpuInfo { name: string; dedicatedVramBytes: number; integrated: boolean; }
export interface HardwareInfo {
  ramBytes: number; cpuLogical: number; gpus: GpuInfo[]; onBattery: boolean; powerSaver: boolean;
  recommendedPreset: PerformancePreset;
}
export type PerformancePreset = 'portable' | 'desktop';
export type TexTool =
  | 'latexmk' | 'pdflatex' | 'xelatex' | 'lualatex' | 'biber' | 'bibtex' | 'makeindex'
  | 'synctex' | 'kpsewhich' | 'tectonic' | 'perl' | 'initexmf';
export type MiktexAutoInstall = 'yes' | 'no' | 'ask';
export interface TexDistribution {
  kind: 'texlive' | 'miktex' | 'tectonicOnly' | 'none'; year: number | null; version: string | null;
  binDir: AbsPath | null; tools: Partial<Record<TexTool, AbsPath>>; perlUsable: boolean;
  miktexAutoInstall: MiktexAutoInstall | null; tectonicVersion: string | null;
}
export type EnvComponentId =
  | 'texDistribution' | 'latexmk' | 'perl' | 'engines' | 'biber' | 'synctex' | 'tectonic'
  | 'ollama' | 'claude' | 'codex' | 'git' | 'pwsh' | 'hardware';
export type EnvState = 'checking' | 'found' | 'missing' | 'warning' | 'error';
export type EnvAction =
  | { type: 'link'; label: string; url: string }
  | { type: 'command'; label: string; command: 'tectonicDownload' | 'ollamaStart' | 'miktexAutoInstall' | 'setTexPath' };
export interface EnvItem {
  id: EnvComponentId; state: EnvState; label: string; version: string | null; path: AbsPath | null;
  detail: string | null; actions: EnvAction[];
}
export interface EnvReport { items: EnvItem[]; tex: TexDistribution; hardware: HardwareInfo; detectedAtMs: number; }
export interface TectonicInstall { path: AbsPath; version: string; }
export interface DownloadProgressEvent { receivedBytes: number; totalBytes: number | null; }

// ============ Réglages ============
export type SettingsScope = 'user' | 'project';
export type RecipeId = 'latexmkPdf' | 'latexmkXe' | 'latexmkLua' | 'directPdf' | 'directXe' | 'directLua' | 'tectonic';
export interface TerminalProfileConfig {
  id: string; label: string; command: string; args: string[]; env: Record<string, string>;
  cwd: 'projectDir' | 'rootDocDir' | 'home'; submenu: { label: string; args: string[] }[];
}
export interface Settings {                     // objet plat, clés pointées (voir 3.6 pour défauts et bornes)
  'appearance.theme': 'system' | 'light' | 'dark';
  'appearance.density': 'compact' | 'comfort';
  'appearance.uiScale': number | null;
  'appearance.reduceMotion': 'system' | 'on' | 'off';
  'window.nativeTitleBar': boolean;
  'editor.fontFamily': string;
  'editor.fontSize': number;
  'editor.lineHeight': number;
  'editor.tabSize': number;
  'editor.insertSpaces': boolean;
  'editor.wordWrap': boolean;
  'editor.ligatures': boolean;
  'editor.autoSave': 'off' | 'onFocusChange' | 'afterDelay';
  'editor.autoSaveDelayMs': number;
  'editor.newFileEol': 'lf' | 'crlf';
  'editor.newFileEncoding': 'utf-8' | 'utf-8-bom';
  'editor.trimTrailingWhitespace': boolean;
  'compile.recipe': RecipeId;
  'compile.autoMode': 'onSave' | 'idle' | 'off';
  'compile.debounceMs': number;
  'compile.externalQuietMs': number;
  'compile.outDir': string;
  'compile.copyPdfToRootDir': boolean;
  'compile.revealProblems': 'always' | 'never' | 'ifClosed';
  'compile.shellEscape': boolean;
  'compile.saveAllBeforeBuild': boolean;
  'compile.stallTimeoutMs': number;
  'compile.compileOnOpen': boolean;
  'compile.extraArgs': string[];
  'tex.distribution': 'auto' | 'texlive' | 'miktex' | 'tectonic';
  'tex.binDir': string | null;
  'tex.perlPath': string | null;
  'tex.miktexEnableInstaller': boolean;
  'pdf.rulers': boolean;
  'pdf.followCursor': boolean;
  'pdf.inverseTrigger': 'ctrlClick' | 'doubleClick';
  'pdf.defaultFit': 'textWidth' | 'pageWidth' | 'page';
  'pdf.scrollMode': 'continuous' | 'page';
  'pdf.bitmapCachePages': number;
  'pdf.maxDevicePixelRatio': number;
  'synctex.backend': 'auto' | 'native' | 'cli';
  'synctex.markerMs': number;
  'terminal.defaultProfile': string;
  'terminal.fontFamily': string | null;
  'terminal.fontSize': number;
  'terminal.scrollback': number;
  'terminal.webgl': 'auto' | 'on' | 'off';
  'terminal.confirmMultilinePaste': boolean;
  'terminal.profiles': TerminalProfileConfig[];
  'ai.enabled': boolean;
  'ai.ollamaHost': string;
  'ai.chatModel': string | null;
  'ai.numCtx': number;
  'ai.temperature': number;
  'ai.keepAlive': string;
  'ai.errorContextLines': number;
  'ai.fim.enabled': boolean;          // réservé v1, ignoré au MVP
  'ai.fim.model': string | null;      // réservé v1
  'ai.providers': ProviderConfig[];   // Palier 1b : fournisseurs distants (sans clé API)
  'layout.preset': 'writing' | 'debug' | 'agent' | 'review';
  'layout.assistantMode': 'auto' | 'column' | 'tab' | 'hidden';
  'keyboard.profile': 'texstudio' | 'vscode';
  'keyboard.layout': 'auto' | 'azertyFr' | 'qwertyUs';
  'keyboard.keepTexstudioFormatting': boolean;
  'performance.preset': PerformancePreset;
  'project.rootFollowsActive': boolean;
  'files.exclude': string[];
  'onboarding.completed': boolean;
  'dev.showMetrics': boolean;
}
export type SettingsPatch = { [K in keyof Settings]?: Settings[K] | null };
export interface SettingsSnapshot {
  effective: Settings; defaults: Settings;
  user: SettingsPatch; project: SettingsPatch | null;   // valeurs explicitement définies à chaque niveau
}
export type KeyScope = 'global' | 'editor' | 'pdf' | 'terminal' | 'chat' | 'list' | 'diff' | 'completion' | 'outline';
export interface KeybindingOverride { command: string; key: string | null; when: KeyScope | null; }
// key : modificateurs dans l'ordre Ctrl+Alt+Shift+Meta puis KeyboardEvent.code, accords séparés par un espace,
// ex. "Ctrl+Shift+KeyP", "Ctrl+Backquote", "Ctrl+KeyM Ctrl+KeyA" ; null = raccourci supprimé
export interface KeybindingsFile { version: 1; profile: 'texstudio' | 'vscode'; overrides: KeybindingOverride[]; }

// ============ Espace de travail ============
export interface WorkspaceBlob { version: number; [key: string]: unknown; }

// ============ Projet ============
export type TrustState = 'trusted' | 'restricted' | 'unknown';
export type TrustReason = 'latexmkrc' | 'shellEscape' | 'projectSettings';
export type TexProgram = 'pdflatex' | 'xelatex' | 'lualatex' | 'latex' | 'tectonic';
export interface MagicComments {
  root: string | null; program: TexProgram | null; programRaw: string | null; spellcheck: string | null;
  encoding: string | null; bibProgram: 'biber' | 'bibtex' | null; lwRecipe: string | null;
}
export type RootReason =
  | 'explicit' | 'magicComment' | 'includesActive' | 'subfiles' | 'activeHasDocumentclass'
  | 'nameHeuristic' | 'singleCandidate' | 'ambiguous' | 'none';
export interface RootInfo {
  rootRel: RelPath | null; reason: RootReason; candidates: RelPath[]; magic: MagicComments;
  recipe: RecipeId; recipeFromMagic: boolean; includes: RelPath[];  // fichiers inclus transitivement par la racine
}
export interface ProjectInfo {
  rootDir: AbsPath; name: string; singleFile: boolean; trust: TrustState;
  trustReasons: TrustReason[]; root: RootInfo; hasTexFiles: boolean;
  outDir: RelPath; pdfUpToDate: boolean;
}
export type FileRole = 'tex' | 'bib' | 'sty' | 'cls' | 'image' | 'pdf' | 'aux' | 'other';
export interface FsEntry { rel: RelPath; kind: EntryKind; sizeBytes: number; mtimeMs: number; role: FileRole; excluded: boolean; }
export interface FileTreeSnapshot { entries: FsEntry[]; truncated: boolean; }   // 20 000 entrées maximum
export interface FsChange {
  rel: RelPath; kind: 'created' | 'modified' | 'removed' | 'renamed'; fromRel: RelPath | null;
  entryKind: EntryKind; external: boolean; hash: string | null; mtimeMs: number | null;
}
export interface FsChangedEvent { changes: FsChange[]; }
export type OutlineKind =
  | 'preamble' | 'documentclass' | 'package' | 'localSty' | 'part' | 'chapter' | 'section'
  | 'subsection' | 'subsubsection' | 'paragraph' | 'appendix' | 'label' | 'figure' | 'table'
  | 'todo' | 'include';
export interface OutlineNode {
  id: string; kind: OutlineKind; level: number; title: string; rel: RelPath; line: number;
  starred: boolean; children: OutlineNode[];
}
export interface Outline { rootRel: RelPath | null; nodes: OutlineNode[]; generatedAtMs: number; }
export interface BufferReport { rel: RelPath; version: number; dirty: boolean; text: string | null; }
// text non null seulement si dirty et modifié depuis le dernier rapport ; un tampon absent de la liste est fermé
export interface SelectionReport { rel: RelPath; ranges: { from: Pos; to: Pos }[]; text: string; }  // text tronqué à 64 Kio
export interface EditorStateReport { activeRel: RelPath | null; buffers: BufferReport[]; selection: SelectionReport | null; }

// ============ Recherche ============
export interface SearchReq {
  query: string; isRegex: boolean; caseSensitive: boolean; wholeWord: boolean;
  scope: 'project' | 'openFiles'; openRels: RelPath[]; includeGlobs: string[]; excludeGlobs: string[];
  maxResults: number;                                       // 1..20 000
}
export interface SearchMatch { line: number; column: number; length: number; preview: string; previewColumn: number; }
export interface SearchResultsEvent { jobId: string; rel: RelPath; matches: SearchMatch[]; }
export interface SearchDoneEvent {
  jobId: string; totalMatches: number; totalFiles: number; truncated: boolean; durationMs: number; error: IpcError | null;
}
export interface ReplaceReq { search: SearchReq; replacement: string; rels: RelPath[]; }  // syntaxe $1, ${nom}
export interface ReplaceResult { filesChanged: number; replacements: number; failed: { rel: RelPath; error: IpcError }[]; }

// ============ Fichiers ============
export type TextEncoding = 'utf-8' | 'utf-8-bom' | 'utf-16le' | 'windows-1252' | 'iso-8859-1';
export type Eol = 'lf' | 'crlf';
export interface FileContent {
  rel: RelPath; text: string; encoding: TextEncoding; eol: Eol; mixedEol: boolean;
  hash: string; mtimeMs: number; sizeBytes: number; readOnly: boolean;
}
export interface WriteFileReq {
  rel: RelPath; text: string; encoding: TextEncoding; eol: Eol;
  expectedHash: string | null; force: boolean; create: boolean;
}
export interface WriteResult { hash: string; mtimeMs: number; sizeBytes: number; }

// ============ Compilation, journal, PDF ============
export interface Recipe {
  id: RecipeId; label: string; engine: 'pdflatex' | 'xelatex' | 'lualatex' | 'xetexTectonic';
  available: boolean; unavailableReason: string | null; commandPreview: string;
}
export type CompileKind = 'build' | 'bibliography' | 'clean';
export type CompileTrigger = 'manual' | 'manualNoView' | 'save' | 'idle' | 'external' | 'open' | 'api';
export interface CompileStartReq { kind: CompileKind; trigger: CompileTrigger; recipe?: RecipeId | null; rootRel?: RelPath | null; }
export interface CompileAck { jobId: string; state: 'started' | 'queued' | 'waitingQuiet'; replacedJobId: string | null; }
export interface CompileStartedEvent {
  jobId: string; kind: CompileKind; trigger: CompileTrigger; recipe: RecipeId; rootRel: RelPath;
  commandLine: string; startedAtMs: number;
}
export type CompilePhase = 'starting' | 'latex' | 'bibtex' | 'biber' | 'makeindex' | 'tectonic' | 'finishing';
export interface CompileProgressEvent {
  jobId: string; phase: CompilePhase; pass: number | null; elapsedMs: number;
  lastLine: string | null; installingPackage: string | null;
}
export interface CompileOutputEvent { jobId: string; stream: 'stdout' | 'stderr'; chunk: string; }
export type Severity = 'error' | 'warning' | 'badbox' | 'info';
export type DiagnosticCode =
  | 'undefinedControlSequence' | 'missingFile' | 'missingDollar' | 'runawayArgument' | 'unknownEnvironment'
  | 'beginEndMismatch' | 'undefinedReference' | 'undefinedCitation' | 'multiplyDefinedLabel' | 'rerunNeeded'
  | 'overfullHbox' | 'underfullHbox' | 'overfullVbox' | 'underfullVbox' | 'fontWarning'
  | 'packageError' | 'packageWarning' | 'classError' | 'classWarning' | 'latexError' | 'latexWarning'
  | 'bibError' | 'bibWarning' | 'emergencyStop' | 'fatal' | 'other';
export interface Diagnostic {
  id: string; severity: Severity; code: DiagnosticCode; file: FileLoc | null; line: number | null;
  endLine: number | null; message: string; detail: string | null; command: string | null;
  package: string | null; logLine: number; raw: string;
  source: 'latex' | 'latexmk' | 'bibtex' | 'biber' | 'makeindex' | 'tectonic';
}
export interface DiagnosticCounts { errors: number; warnings: number; badBoxes: number; infos: number; }
export interface PdfDocumentRef {
  buildId: string; url: string; pdfAbs: AbsPath; sizeBytes: number; mtimeMs: number; stale: boolean;
}
export type CompileStatusKind = 'success' | 'failure' | 'cancelled' | 'stalled' | 'spawnError';
export interface CompileResult {
  jobId: string; kind: CompileKind; trigger: CompileTrigger; recipe: RecipeId; rootRel: RelPath;
  status: CompileStatusKind; exitCode: number | null; durationMs: number; finishedAtMs: number;
  diagnostics: Diagnostic[]; counts: DiagnosticCounts; pdf: PdfDocumentRef | null;
  synctex: boolean; logAbs: AbsPath | null; message: string | null;
}
export interface CompileStatus {
  running: CompileStartedEvent | null; queued: { kind: CompileKind; trigger: CompileTrigger } | null;
  last: CompileResult | null; lastSuccessPdf: PdfDocumentRef | null;
}
export interface PackageInstallEvent { jobId: string; package: string; state: 'installing' | 'installed' | 'failed'; }
export interface LogText { jobId: string; text: string; truncated: boolean; }

// ============ SyncTeX ============
export interface PdfRect { page: number; x: number; y: number; width: number; height: number; }
export interface SyncForwardReq { rel: RelPath; line: number; column: number | null; }
export interface SyncForwardResult { buildId: string; rects: PdfRect[]; }
export interface SyncInverseReq { buildId: string; page: number; x: number; y: number; wordHint: string | null; }
export interface SyncInverseResult { file: FileLoc; line: number; column: number | null; }
export interface SynctexStatus {
  available: boolean; backend: 'native' | 'cli' | null; buildId: string | null;
  medianQueryMs: number | null; reason: string | null;
}

// ============ Terminal ============
export interface TerminalProfile {
  id: string; label: string; command: string; args: string[]; env: Record<string, string>;
  cwd: 'projectDir' | 'rootDocDir' | 'home'; submenu: { label: string; args: string[] }[];
  builtin: boolean; available: boolean; resolvedExe: AbsPath | null; unavailableReason: string | null;
}
export interface PtySpawnReq { profileId: string; cols: number; rows: number; argsOverride?: string[] | null; }
export interface PtySession {
  sessionId: string; profileId: string; title: string; pid: number; cwd: AbsPath; exe: AbsPath; startedAtMs: number;
}
export type PtyData = ArrayBuffer | string;     // ArrayBuffer (UTF-8 brut) en nominal ; string seulement en repli (voir TRM-02)
export interface PtyAttachResult { session: PtySession; backlog: string; }
export interface PtyExitEvent { sessionId: string; exitCode: number | null; }
export interface PtyForeground { running: boolean; name: string | null; pid: number | null; }

// ============ Ollama et assistant ============
export type OllamaState = 'online' | 'offline' | 'starting' | 'notInstalled';
export interface LoadedModel { name: string; sizeBytes: number; sizeVramBytes: number; expiresAtMs: number | null; }
export interface OllamaStatus {
  state: OllamaState; host: string; version: string | null; binaryPath: AbsPath | null;
  loaded: LoadedModel[]; checkedAtMs: number;
}
export type ModelRole = 'chat' | 'fim' | 'embedding' | 'vision';
export interface ModelInfo {
  name: string; digest: string; sizeBytes: number; family: string | null; parameterSize: string | null;
  quantization: string | null; capabilities: string[]; roles: ModelRole[]; contextLength: number | null;
  loaded: boolean; modifiedAtMs: number;
}
export interface PullProgressEvent { pullId: string; model: string; status: string; completedBytes: number | null; totalBytes: number | null; }
export interface PullDoneEvent { pullId: string; model: string; ok: boolean; error: IpcError | null; }
export interface ChatMessage { role: 'system' | 'user' | 'assistant'; content: string; }
export interface ChatOptions {
  numCtx: number; temperature: number; topP?: number | null; numPredict?: number | null;
  seed?: number | null; stop?: string[] | null;
}
export interface ChatStartReq {
  model: string; messages: ChatMessage[]; options: ChatOptions; keepAlive?: string | null;
  format?: unknown | null;            // 'json' ou schéma JSON (sortie structurée), null sinon
  think?: boolean | null;
  // Palier 1b : fournisseur cible. Absent ou id du Ollama intégré => chemin Ollama local inchangé ;
  // sinon routage vers le fournisseur distant correspondant.
  providerId?: string | null;
}
export interface ChatStats {
  promptTokens: number; evalTokens: number; loadMs: number; promptEvalMs: number; evalMs: number;
  totalMs: number; firstTokenMs: number | null; tokensPerSecond: number | null;
}
export type ChatStreamEvent =
  | { type: 'loading'; model: string; sizeBytes: number | null }
  | { type: 'delta'; content: string; thinking: string | null }
  | { type: 'done'; stats: ChatStats; doneReason: string | null }
  | { type: 'error'; error: IpcError };
export interface ContextChip {
  kind: 'file' | 'selection' | 'errors' | 'preamble' | 'extraFile' | 'kb';
  label: string; rel: RelPath | null; fromLine: number | null; toLine: number | null; chars: number;
}
export interface ChatTurnRecord {
  id: string; role: 'user' | 'assistant' | 'system'; content: string; model: string | null; atMs: number;
  chips: ContextChip[]; stats: ChatStats | null; error: string | null;
}
export interface ConversationMeta {
  id: string; title: string; model: string | null; createdAtMs: number; updatedAtMs: number; turnCount: number;
}
export interface Conversation { meta: ConversationMeta; turns: ChatTurnRecord[]; }

// ============ Fournisseurs d'IA (Palier 1b) ============
// camelCase, miroir de `crate::provider::ProviderKind` (serde camelCase). Les clés API ne
// transitent jamais dans ces types sauf `key` de provider_set_key ; elles ne sont jamais relues.
export type ProviderKind = 'ollama' | 'openaiCompat' | 'anthropic';
export interface ProviderInfo {
  id: string; kind: ProviderKind; label: string; baseUrl: string; enabled: boolean;
  defaultModel: string | null; isRemote: boolean; hasKey: boolean;
}
export interface ProviderUpsertReq {
  id: string; kind: ProviderKind; label: string; baseUrl: string; enabled: boolean; defaultModel: string | null;
}
// Miroir de `crate::provider::ProviderConfig`, persisté dans le réglage `ai.providers`
// (jamais la clé API, qui vit dans le trousseau de l'OS).
export interface ProviderConfig {
  id: string; kind: ProviderKind; label: string; baseUrl: string; enabled: boolean; defaultModel: string | null;
}

// ============ Base de connaissances (Palier 2) ============
// Deux modes de recherche : plein texte (FTS5) ou hybride (fusion RRF FTS5 + vectoriel).
// Tant que les embeddings de requête ne sont pas câblés (tranche E), `hybrid` retombe sur FTS5.
export type KbSearchMode = 'fts' | 'hybrid';
export type KbSourceKind = 'cwl' | 'sty' | 'packageDoc' | 'dependency';
export interface KbSearchHit {
  docId: number;
  sourceKind: string;
  sourcePath: string;
  title: string | null;
  snippet: string;
  score: number;
  meta: [string, string][];
}
export interface KbSearchReq { query: string; limit: number; mode: KbSearchMode; }
export interface KbIngestFolderReq { root: AbsPath; sourceKind: KbSourceKind; }
export interface KbIngestionSummary { added: number; updated: number; skippedSame: number; errors: number; }
export interface KbSourceCount { kind: string; count: number; }
export interface KbStatsInfo { documents: number; bytesTotal: number; bySourceKind: KbSourceCount[]; }
export interface KbEmbedPendingReq { batch: number; }
export interface KbEmbedPendingRes { processed: number; }
