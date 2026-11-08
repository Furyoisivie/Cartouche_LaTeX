// SPDX-License-Identifier: GPL-3.0-or-later
// Un abonnement typé par événement du contrat (3.4.6, 21 événements).
import { backend, type Unlisten } from './transport';
import type * as T from './types';

export interface EventPayloads {
  'app://notify': T.AppNotification;
  'app://open-request': T.OpenRequestEvent;
  'power://changed': T.PowerEvent;
  'env://item': T.EnvItem;
  'tectonic://progress': T.DownloadProgressEvent;
  'settings://changed': T.SettingsSnapshot;
  'project://root-changed': T.RootInfo;
  'project://outline': T.Outline;
  'project://trust-changed': T.ProjectInfo;
  'fs://changed': T.FsChangedEvent;
  'search://results': T.SearchResultsEvent;
  'search://done': T.SearchDoneEvent;
  'compile://started': T.CompileStartedEvent;
  'compile://progress': T.CompileProgressEvent;
  'compile://output': T.CompileOutputEvent;
  'compile://finished': T.CompileResult;
  'compile://package-install': T.PackageInstallEvent;
  'pty://exit': T.PtyExitEvent;
  'ollama://status': T.OllamaStatus;
  'ollama://pull-progress': T.PullProgressEvent;
  'ollama://pull-done': T.PullDoneEvent;
}
export type EventName = keyof EventPayloads;

export const EVENT_NAMES: EventName[] = [
  'app://notify', 'app://open-request', 'power://changed', 'env://item', 'tectonic://progress',
  'settings://changed', 'project://root-changed', 'project://outline', 'project://trust-changed', 'fs://changed',
  'search://results', 'search://done', 'compile://started', 'compile://progress', 'compile://output',
  'compile://finished', 'compile://package-install', 'pty://exit', 'ollama://status', 'ollama://pull-progress',
  'ollama://pull-done',
];

export async function on<E extends EventName>(event: E, cb: (p: EventPayloads[E]) => void): Promise<Unlisten> {
  const b = await backend();
  return b.listen<EventPayloads[E]>(event, cb);
}

type Cb<E extends EventName> = (p: EventPayloads[E]) => void;
export const onAppNotify = (cb: Cb<'app://notify'>) => on('app://notify', cb);
export const onAppOpenRequest = (cb: Cb<'app://open-request'>) => on('app://open-request', cb);
export const onPowerChanged = (cb: Cb<'power://changed'>) => on('power://changed', cb);
export const onEnvItem = (cb: Cb<'env://item'>) => on('env://item', cb);
export const onTectonicProgress = (cb: Cb<'tectonic://progress'>) => on('tectonic://progress', cb);
export const onSettingsChanged = (cb: Cb<'settings://changed'>) => on('settings://changed', cb);
export const onProjectRootChanged = (cb: Cb<'project://root-changed'>) => on('project://root-changed', cb);
export const onProjectOutline = (cb: Cb<'project://outline'>) => on('project://outline', cb);
export const onProjectTrustChanged = (cb: Cb<'project://trust-changed'>) => on('project://trust-changed', cb);
export const onFsChanged = (cb: Cb<'fs://changed'>) => on('fs://changed', cb);
export const onSearchResults = (cb: Cb<'search://results'>) => on('search://results', cb);
export const onSearchDone = (cb: Cb<'search://done'>) => on('search://done', cb);
export const onCompileStarted = (cb: Cb<'compile://started'>) => on('compile://started', cb);
export const onCompileProgress = (cb: Cb<'compile://progress'>) => on('compile://progress', cb);
export const onCompileOutput = (cb: Cb<'compile://output'>) => on('compile://output', cb);
export const onCompileFinished = (cb: Cb<'compile://finished'>) => on('compile://finished', cb);
export const onCompilePackageInstall = (cb: Cb<'compile://package-install'>) => on('compile://package-install', cb);
export const onPtyExit = (cb: Cb<'pty://exit'>) => on('pty://exit', cb);
export const onOllamaStatus = (cb: Cb<'ollama://status'>) => on('ollama://status', cb);
export const onOllamaPullProgress = (cb: Cb<'ollama://pull-progress'>) => on('ollama://pull-progress', cb);
export const onOllamaPullDone = (cb: Cb<'ollama://pull-done'>) => on('ollama://pull-done', cb);
