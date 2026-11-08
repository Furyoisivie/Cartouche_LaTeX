// SPDX-License-Identifier: GPL-3.0-or-later
// Sessions de terminal (TRM-08 à TRM-10) : onglets, sortie non lue, fin de processus.
import { createStore, produce } from 'solid-js/store';
import * as ipc from '../ipc/commands';
import type { PtySession, TerminalProfile } from '../ipc/types';

export interface TermTab {
  session: PtySession;
  unread: boolean;
  exited: boolean;
  exitCode: number | null;
  argsOverride: string[] | null;
}

interface TerminalState {
  profiles: TerminalProfile[];
  tabs: TermTab[];
  active: string | null;
}
const [term, setTerm] = createStore<TerminalState>({ profiles: [], tabs: [], active: null });
export { term, setTerm };

export async function loadProfiles(): Promise<void> {
  try {
    setTerm('profiles', await ipc.ptyProfiles());
  } catch {
    /* le cœur n'est pas prêt */
  }
}

export function addSession(s: PtySession, argsOverride: string[] | null = null): void {
  setTerm(produce((t) => {
    t.tabs.push({ session: s, unread: false, exited: false, exitCode: null, argsOverride });
    t.active = s.sessionId;
  }));
}
export function replaceSession(oldId: string, s: PtySession): void {
  setTerm(produce((t) => {
    const tab = t.tabs.find((x) => x.session.sessionId === oldId);
    if (tab) {
      tab.session = s; tab.exited = false; tab.exitCode = null; tab.unread = false;
    }
    if (t.active === oldId) t.active = s.sessionId;
  }));
}
export function markExited(id: string, code: number | null): void {
  setTerm('tabs', (x) => x.session.sessionId === id, produce((x) => { x.exited = true; x.exitCode = code; }));
}
export function markUnread(id: string): void {
  if (term.active === id) return;
  setTerm('tabs', (x) => x.session.sessionId === id && !x.unread, 'unread', true);
}
export function activateSession(id: string): void {
  setTerm(produce((t) => {
    t.active = id;
    const tab = t.tabs.find((x) => x.session.sessionId === id);
    if (tab) tab.unread = false;
  }));
}
export function removeSession(id: string): void {
  setTerm(produce((t) => {
    const i = t.tabs.findIndex((x) => x.session.sessionId === id);
    if (i < 0) return;
    t.tabs.splice(i, 1);
    if (t.active === id) t.active = t.tabs[Math.min(i, t.tabs.length - 1)]?.session.sessionId ?? null;
  }));
}
export const activeTab = () => term.tabs.find((t) => t.session.sessionId === term.active) ?? null;
export const activeProfileId = () => activeTab()?.session.profileId ?? null;
export function cycleSession(dir: 1 | -1): boolean {
  if (term.tabs.length < 2) return false;
  const i = term.tabs.findIndex((t) => t.session.sessionId === term.active);
  activateSession(term.tabs[(i + dir + term.tabs.length) % term.tabs.length].session.sessionId);
  return true;
}
