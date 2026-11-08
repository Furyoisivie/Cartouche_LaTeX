// SPDX-License-Identifier: GPL-3.0-or-later
// Fermeture de l'application (ED-05, TRM-08) : tampons sales une fois pour tous, sessions actives.
import * as ipc from '../ipc/commands';
import { backend } from '../ipc/transport';
import { confirmCloseAll } from '../state/editors';
import { term } from '../state/terminal';
import { ask } from '../components/Dialog';
import { flushWorkspace } from './file';

let quitting = false;

async function confirmQuit(): Promise<boolean> {
  if (!(await confirmCloseAll())) return false;
  const live = term.tabs.filter((t) => !t.exited);
  if (live.length) {
    const fgs = await Promise.all(live.map((t) => ipc.ptyForeground({ sessionId: t.session.sessionId }).catch(() => null)));
    const busy = fgs.filter((f) => f?.running).map((f) => f!.name ?? 'un processus');
    if (busy.length) {
      const r = await ask('Sessions de terminal actives', `${busy.join(', ')} ${busy.length > 1 ? 'sont' : 'est'} en cours d'exécution. Quitter termine tous les processus des terminaux.`, [
        { id: 'cancel', label: 'Annuler' }, { id: 'quit', label: 'Quitter', primary: true, danger: true },
      ]);
      if (r.id !== 'quit') return false;
    }
    await Promise.all(live.map((t) => ipc.ptyKill({ sessionId: t.session.sessionId }).catch(() => undefined)));
  }
  flushWorkspace();
  return true;
}

export async function requestQuit(): Promise<void> {
  if (quitting) return;
  quitting = true;
  try {
    if (await confirmQuit()) {
      quitClean = true;
      await (await backend()).window.close();
    }
  } finally {
    quitting = false;
  }
}

let quitClean = false;
/** Intercepte la fermeture de fenêtre (Alt+F4, bouton Fermer). */
export async function installCloseGuard(): Promise<void> {
  const w = (await backend()).window;
  await w.onCloseRequested(async (ev) => {
    if (quitClean) return;
    ev.preventDefault();
    await requestQuit();
  });
}
