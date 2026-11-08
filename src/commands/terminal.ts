// SPDX-License-Identifier: GPL-3.0-or-later
// Terminal : création de sessions par profil, bascule, fermeture avec confirmation (TRM-08), relance (TRM-10).
import * as ipc from '../ipc/commands';
import type { IpcError } from '../ipc/types';
import { registerCommands } from '../palette/commandRegistry';
import { layout, setLayout, showBottom } from '../state/layout';
import { notify } from '../state/notifications';
import { S } from '../state/settings';
import { activeTab, addSession, cycleSession, loadProfiles, removeSession, replaceSession, term } from '../state/terminal';
import { ask } from '../components/Dialog';
import { focusEditor } from './view';
import { createSignal } from 'solid-js';
import { parseSaved, restorePlan, type RestoreItem, type SavedTerminal } from '../terminal/restore';

/** Implémentation de l'hôte xterm (chargée paresseusement) */
type Host = typeof import('../terminal/XtermHost');
let hostMod: Promise<Host> | null = null;
/** Import paresseux de l'hôte xterm. Un échec (chunk introuvable, erreur à l'évaluation du module) est
 *  affiché et n'est pas mémorisé : l'appel suivant réessaie (I-5 de la revue). */
export const xtermHost = (): Promise<Host> =>
  (hostMod ??= import('../terminal/XtermHost').catch((e: unknown) => {
    hostMod = null;
    notify('error', `Chargement du terminal impossible : ${e instanceof Error ? e.message : String(e)}`);
    throw e;
  }));

function revealTerminal(): void {
  if (layout.terminalInDock) setLayout('dockTab', 'terminal');
  else showBottom('terminal');
}

export async function newTerminal(profileId?: string, argsOverride: string[] | null = null): Promise<void> {
  const id = profileId ?? S('terminal.defaultProfile');
  if (!term.profiles.length) await loadProfiles();
  const prof = term.profiles.find((p) => p.id === id);
  if (prof && !prof.available) {
    notify('warning', prof.unavailableReason ?? `${prof.command} introuvable dans le PATH.`);
    return;
  }
  revealTerminal();
  const host = await xtermHost().catch(() => null);
  if (!host) return;
  try {
    const { session } = await host.spawnSession(id, argsOverride);
    addSession(session, argsOverride);
    requestAnimationFrame(() => host.focusSession(session.sessionId));
  } catch (e) {
    notify('error', (e as IpcError).message);
  }
}

export async function restartSession(oldId: string): Promise<void> {
  const tab = term.tabs.find((t) => t.session.sessionId === oldId);
  if (!tab) return;
  const host = await xtermHost();
  try {
    const { session } = await host.spawnSession(tab.session.profileId, tab.argsOverride, oldId);
    replaceSession(oldId, session);
  } catch (e) {
    notify('error', (e as IpcError).message);
  }
}

export async function closeSession(id: string): Promise<void> {
  const tab = term.tabs.find((t) => t.session.sessionId === id);
  if (!tab) return;
  if (!tab.exited) {
    const fg = await ipc.ptyForeground({ sessionId: id }).catch(() => null);
    if (fg?.running) {
      const r = await ask('Terminal en cours d\'exécution', `${fg.name ?? 'Un processus'} est en cours d'exécution dans ce terminal. Terminer ?`, [
        { id: 'cancel', label: 'Annuler' }, { id: 'kill', label: 'Terminer', primary: true, danger: true },
      ]);
      if (r.id !== 'kill') return;
    }
    await ipc.ptyKill({ sessionId: id }).catch(() => undefined);
  }
  (await xtermHost()).disposeSession(id);
  removeSession(id);
}

/** Ctrl+² : ouvre le terminal et y place le focus, ou rend le focus à l'éditeur. */
export async function toggleTerminal(): Promise<void> {
  const inTerm = document.activeElement?.closest('.xterm');
  if (inTerm) {
    focusEditor();
    return;
  }
  revealTerminal();
  if (!term.tabs.length) return newTerminal();
  const a = activeTab();
  if (a) requestAnimationFrame(() => void xtermHost().then((h) => h.focusSession(a.session.sessionId)));
}

/** Restauration des sessions (profils seulement) depuis workspace.json (PRJ-08). Rien n'est lancé
 *  d'office : le panneau propose « Rouvrir les terminaux » et le lancement suit un clic (B-1). */
const [pendingRestore, setPendingRestore] = createSignal<SavedTerminal[]>([]);
export function restoreTerminals(raw: unknown): void {
  setPendingRestore(parseSaved(raw));
}
export function pendingRestoreItems(): RestoreItem[] {
  return restorePlan(pendingRestore(), term.profiles);
}
export const hasPendingRestore = () => pendingRestore().length > 0;
export const dismissPendingRestore = () => setPendingRestore([]);
export async function runPendingRestore(): Promise<void> {
  if (!term.profiles.length) await loadProfiles();
  const list = pendingRestoreItems();
  setPendingRestore([]);
  for (const p of list) await newTerminal(p.profileId, p.args);
}

/** Rattachement des sessions vivantes après rechargement du webview (TRM-09). */
export async function reattachSessions(): Promise<void> {
  const live = await ipc.ptyList().catch(() => []);
  if (!live.length) return;
  const host = await xtermHost();
  for (const s of live) {
    try {
      await host.attachSession(s.sessionId);
      addSession(s);
    } catch {
      /* session terminée entre-temps */
    }
  }
}

export function registerTerminalCommands(): void {
  registerCommands([
    { id: 'terminal.toggle', title: 'Basculer le terminal', category: 'Terminal', run: () => void toggleTerminal() },
    { id: 'terminal.new', title: 'Nouveau terminal (profil par défaut)', category: 'Terminal', run: () => void newTerminal() },
    { id: 'terminal.newPowershell', title: 'Nouveau terminal : PowerShell', category: 'Terminal', run: () => void newTerminal('powershell') },
    { id: 'terminal.newCmd', title: 'Nouveau terminal : cmd', category: 'Terminal', run: () => void newTerminal('cmd') },
    { id: 'terminal.newOllama', title: 'Nouveau terminal : Ollama', category: 'Terminal', run: () => void newTerminal('ollama') },
    { id: 'terminal.newClaude', title: 'Nouveau terminal : Claude Code', category: 'Terminal', run: () => void newTerminal('claude') },
    { id: 'terminal.newCodex', title: 'Nouveau terminal : Codex', category: 'Terminal', run: () => void newTerminal('codex') },
    { id: 'terminal.nextSession', title: 'Session de terminal suivante', category: 'Terminal', run: () => cycleSession(1) },
    { id: 'terminal.prevSession', title: 'Session de terminal précédente', category: 'Terminal', run: () => cycleSession(-1) },
    { id: 'terminal.close', title: 'Fermer la session de terminal', category: 'Terminal', run: () => { const a = activeTab(); if (a) void closeSession(a.session.sessionId); }, disabled: () => (activeTab() ? null : 'Aucun terminal') },
    { id: 'terminal.find', title: 'Rechercher dans le terminal', category: 'Terminal', run: () => xtermHost().then((h) => term.active && h.openSearch(term.active)) },
    { id: 'terminal.toRight', title: 'Terminal à droite (à la place du PDF)', category: 'Terminal', run: () => setLayout({ terminalInDock: !layout.terminalInDock, dockTab: layout.terminalInDock ? 'pdf' : 'terminal' }) },
  ]);
}
