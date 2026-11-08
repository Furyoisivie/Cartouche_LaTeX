// SPDX-License-Identifier: GPL-3.0-or-later
// Clavier du terminal (TRM-07) : tout va au processus sauf la liste blanche, gérée par le répartiteur global.
// Ici : copier/coller (Ctrl+C si sélection, Ctrl+V, Ctrl+Shift+C/V) et règle AltGr.
import { isAltGrCharacter } from '../keyboard/keymap';

export type TermKeyAction = 'copy' | 'paste' | 'pass' | 'app';

const WHITELIST = new Set(['F1', 'F5', 'F6', 'F7']);

/** Décide du sort d'une touche dans xterm. `app` = laisser le répartiteur de l'application la traiter. */
export function classifyTermKey(e: KeyboardEvent, hasSelection: boolean): TermKeyAction {
  if (e.type !== 'keydown') return 'pass';
  if (isAltGrCharacter(e)) return 'pass';
  const ctrl = e.ctrlKey && !e.altKey && !e.metaKey;
  if (ctrl && !e.shiftKey && e.code === 'KeyC' && hasSelection) return 'copy';
  if (ctrl && e.shiftKey && e.code === 'KeyC') return 'copy';
  if (ctrl && e.code === 'KeyV') return 'paste';
  if (WHITELIST.has(e.code) && !e.ctrlKey && !e.altKey) return 'app';
  if (e.code === 'F5' && e.shiftKey) return 'app';
  if (ctrl && e.shiftKey && e.code === 'KeyP') return 'app';
  if (ctrl && !e.shiftKey && (e.code === 'KeyP' || e.code === 'KeyJ' || e.code === 'Backquote' || e.code === 'Tab')) return 'app';
  if (ctrl && e.shiftKey && (e.code === 'Tab' || e.code === 'Backquote' || e.code === 'KeyF')) return 'app';
  if (ctrl && (e.code === 'PageDown' || e.code === 'PageUp' || e.code === 'F6')) return 'app';
  return 'pass';
}
