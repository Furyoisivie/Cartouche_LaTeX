// SPDX-License-Identifier: GPL-3.0-or-later
// Un wrapper typé par commande du contrat IPC (3.4.3, 74 commandes). Seul point d'appel à invoke.
import { backend, type ChannelLike } from './transport';
import type * as T from './types';

export const COMMAND_NAMES = [
  'app_bootstrap', 'app_metrics_report', 'app_metrics_get', 'app_notify_action', 'sys_keyboard_layout', 'sys_hardware',
  'env_detect', 'tectonic_download', 'tectonic_download_cancel', 'tex_miktex_set_autoinstall',
  'settings_get', 'settings_set', 'keybindings_get', 'keybindings_set', 'keybindings_import', 'keybindings_export',
  'workspace_get', 'workspace_set',
  'project_open', 'project_close', 'project_recent_list', 'project_recent_remove', 'project_set_trust',
  'project_set_root', 'project_set_active_file', 'project_list_files', 'project_get_outline', 'editor_state_report',
  'search_start', 'search_cancel', 'search_replace',
  'fs_read_file', 'fs_write_file', 'fs_create', 'fs_rename', 'fs_delete',
  'compile_start', 'compile_cancel', 'compile_status', 'compile_recipes', 'compile_log_read',
  'pdf_open_existing',
  'synctex_forward', 'synctex_inverse', 'synctex_status',
  'pty_profiles', 'pty_spawn', 'pty_write', 'pty_resize', 'pty_kill', 'pty_list', 'pty_attach', 'pty_foreground',
  'ollama_status', 'ollama_start_server', 'ollama_list_models', 'ollama_pull', 'ollama_pull_cancel',
  'ai_chat_start', 'ai_chat_cancel',
  'chat_list', 'chat_create', 'chat_load', 'chat_append',
  'pdf_open_external',
  'provider_list', 'provider_upsert', 'provider_remove', 'provider_set_key', 'provider_models',
  'kb_search', 'kb_ingest_folder', 'kb_stats', 'kb_embed_pending',
] as const;
export type CommandName = (typeof COMMAND_NAMES)[number];

export function isIpcError(e: unknown): e is T.IpcError {
  return !!e && typeof e === 'object' && 'code' in e && 'message' in e;
}

function toIpcError(e: unknown): T.IpcError {
  if (isIpcError(e)) return { code: e.code, message: e.message, details: (e as T.IpcError).details ?? null };
  if (typeof e === 'string') {
    try {
      const parsed = JSON.parse(e);
      if (isIpcError(parsed)) return parsed;
    } catch {
      /* chaîne brute */
    }
    return { code: 'internal', message: e, details: null };
  }
  return { code: 'internal', message: e instanceof Error ? e.message : String(e), details: null };
}

async function call<R>(cmd: CommandName, args?: Record<string, unknown>): Promise<R> {
  const b = await backend();
  try {
    return await b.invoke<R>(cmd, args);
  } catch (e) {
    throw toIpcError(e);
  }
}
const req = <R>(cmd: CommandName, r: unknown) => call<R>(cmd, { req: r });

// ---- Application et système
export const appBootstrap = () => call<T.Bootstrap>('app_bootstrap');
export const appMetricsReport = (r: T.MetricsReport) => req<void>('app_metrics_report', r);
export const appMetricsGet = () => call<T.MetricsSnapshot>('app_metrics_get');
export const appNotifyAction = (r: { id: string; actionId: string }) => req<void>('app_notify_action', r);
export const sysKeyboardLayout = () => call<T.KeyboardLayoutInfo>('sys_keyboard_layout');
export const sysHardware = () => call<T.HardwareInfo>('sys_hardware');
// ---- Environnement TeX
export const envDetect = (r: { force: boolean }) => req<T.EnvReport>('env_detect', r);
export const tectonicDownload = () => call<T.TectonicInstall>('tectonic_download');
export const tectonicDownloadCancel = () => call<boolean>('tectonic_download_cancel');
export const texMiktexSetAutoinstall = (r: { mode: T.MiktexAutoInstall }) =>
  req<T.TexDistribution>('tex_miktex_set_autoinstall', r);
// ---- Réglages et raccourcis
export const settingsGet = () => call<T.SettingsSnapshot>('settings_get');
export const settingsSet = (r: { scope: T.SettingsScope; patch: T.SettingsPatch }) =>
  req<T.SettingsSnapshot>('settings_set', r);
export const keybindingsGet = () => call<T.KeybindingsFile>('keybindings_get');
export const keybindingsSet = (r: T.KeybindingsFile) => req<void>('keybindings_set', r);
// M-1 : le cœur ouvre lui-même le dialogue natif, le webview ne fournit aucun chemin ; `null` = annulé.
export const keybindingsImport = () => call<T.KeybindingsFile | null>('keybindings_import');
export const keybindingsExport = () => call<T.AbsPath | null>('keybindings_export');
// ---- Espace de travail
export const workspaceGet = () => call<T.WorkspaceBlob | null>('workspace_get');
export const workspaceSet = (r: T.WorkspaceBlob) => req<void>('workspace_set', r);
// ---- Projet
export const projectOpen = (r: { path: T.AbsPath }) => req<T.ProjectInfo>('project_open', r);
export const projectClose = () => call<void>('project_close');
export const projectRecentList = () => call<T.RecentProject[]>('project_recent_list');
export const projectRecentRemove = (r: { path: T.AbsPath }) => req<T.RecentProject[]>('project_recent_remove', r);
export const projectSetTrust = (r: { trusted: boolean }) => req<T.ProjectInfo>('project_set_trust', r);
export const projectSetRoot = (r: { rel: T.RelPath | null }) => req<T.RootInfo>('project_set_root', r);
export const projectSetActiveFile = (r: { rel: T.RelPath | null }) => req<T.RootInfo>('project_set_active_file', r);
export const projectListFiles = () => call<T.FileTreeSnapshot>('project_list_files');
export const projectGetOutline = () => call<T.Outline>('project_get_outline');
export const editorStateReport = (r: T.EditorStateReport) => req<void>('editor_state_report', r);
// ---- Recherche
export const searchStart = (r: T.SearchReq) => req<{ jobId: string }>('search_start', r);
export const searchCancel = (r: { jobId: string }) => req<void>('search_cancel', r);
export const searchReplace = (r: T.ReplaceReq) => req<T.ReplaceResult>('search_replace', r);
// ---- Fichiers
export const fsReadFile = (r: { rel: T.RelPath; encoding?: T.TextEncoding | null }) =>
  req<T.FileContent>('fs_read_file', r);
export const fsWriteFile = (r: T.WriteFileReq) => req<T.WriteResult>('fs_write_file', r);
export const fsCreate = (r: { rel: T.RelPath; kind: T.EntryKind }) => req<T.FsEntry>('fs_create', r);
export const fsRename = (r: { fromRel: T.RelPath; toRel: T.RelPath }) => req<void>('fs_rename', r);
export const fsDelete = (r: { rel: T.RelPath }) => req<void>('fs_delete', r);
// ---- Compilation
export const compileStart = (r: T.CompileStartReq) => req<T.CompileAck>('compile_start', r);
export const compileCancel = () => call<boolean>('compile_cancel');
export const compileStatus = () => call<T.CompileStatus>('compile_status');
export const compileRecipes = () => call<T.Recipe[]>('compile_recipes');
export const compileLogRead = (r: { jobId?: string | null }) => req<T.LogText>('compile_log_read', r);
// ---- PDF
export const pdfOpenExisting = (r: { rootRel?: T.RelPath | null }) =>
  req<T.PdfDocumentRef | null>('pdf_open_existing', r);
/** Ajout (I-1) : le cœur ouvre le dernier PDF compilé dans la visionneuse par défaut. */
export const pdfOpenExternal = () => call<void>('pdf_open_external');
// ---- SyncTeX
export const synctexForward = (r: T.SyncForwardReq) => req<T.SyncForwardResult>('synctex_forward', r);
export const synctexInverse = (r: T.SyncInverseReq) => req<T.SyncInverseResult | null>('synctex_inverse', r);
export const synctexStatus = () => call<T.SynctexStatus>('synctex_status');
// ---- Terminal
export const ptyProfiles = () => call<T.TerminalProfile[]>('pty_profiles');
export const ptySpawn = (r: T.PtySpawnReq, onData: ChannelLike<T.PtyData>) =>
  call<T.PtySession>('pty_spawn', { req: r, onData });
export const ptyWrite = (r: { sessionId: string; data: string }) => req<void>('pty_write', r);
export const ptyResize = (r: { sessionId: string; cols: number; rows: number }) => req<void>('pty_resize', r);
export const ptyKill = (r: { sessionId: string }) => req<void>('pty_kill', r);
export const ptyList = () => call<T.PtySession[]>('pty_list');
export const ptyAttach = (r: { sessionId: string }, onData: ChannelLike<T.PtyData>) =>
  call<T.PtyAttachResult>('pty_attach', { req: r, onData });
export const ptyForeground = (r: { sessionId: string }) => req<T.PtyForeground>('pty_foreground', r);
// ---- Ollama et IA
export const ollamaStatus = (r: { probe: boolean }) => req<T.OllamaStatus>('ollama_status', r);
export const ollamaStartServer = () => call<T.OllamaStatus>('ollama_start_server');
export const ollamaListModels = () => call<T.ModelInfo[]>('ollama_list_models');
export const ollamaPull = (r: { model: string }) => req<{ pullId: string }>('ollama_pull', r);
export const ollamaPullCancel = (r: { pullId: string }) => req<void>('ollama_pull_cancel', r);
export const aiChatStart = (r: T.ChatStartReq, onEvent: ChannelLike<T.ChatStreamEvent>) =>
  call<{ requestId: string }>('ai_chat_start', { req: r, onEvent });
export const aiChatCancel = (r: { requestId: string }) => req<void>('ai_chat_cancel', r);
export const chatList = () => call<T.ConversationMeta[]>('chat_list');
export const chatCreate = (r: { title: string; model: string | null }) => req<T.ConversationMeta>('chat_create', r);
export const chatLoad = (r: { id: string }) => req<T.Conversation>('chat_load', r);
export const chatAppend = (r: { id: string; turns: T.ChatTurnRecord[] }) => req<T.ConversationMeta>('chat_append', r);
// ---- Fournisseurs d'IA (Palier 1b)
export const providerList = () => call<T.ProviderInfo[]>('provider_list');
export const providerUpsert = (r: T.ProviderUpsertReq) => req<T.ProviderInfo>('provider_upsert', r);
export const providerRemove = (r: { id: string }) => req<void>('provider_remove', r);
/** Enregistre ou efface (clé vide) la clé API. La clé n'est jamais relue par la suite. */
export const providerSetKey = (r: { id: string; key: string }) => req<void>('provider_set_key', r);
export const providerModels = (r: { id: string }) => req<T.ModelInfo[]>('provider_models', r);
// ---- Base de connaissances (Palier 2)
export const kbSearch = (r: T.KbSearchReq) => req<T.KbSearchHit[]>('kb_search', r);
export const kbIngestFolder = (r: T.KbIngestFolderReq) => req<T.KbIngestionSummary>('kb_ingest_folder', r);
export const kbStats = () => call<T.KbStatsInfo>('kb_stats');
export const kbEmbedPending = (r: T.KbEmbedPendingReq) => req<T.KbEmbedPendingRes>('kb_embed_pending', r);
