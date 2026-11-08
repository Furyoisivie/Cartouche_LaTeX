// SPDX-License-Identifier: GPL-3.0-or-later
// Libellés affichés des combinaisons (KEY-03) : getLayoutMap(), sinon sys_keyboard_layout + tables, sinon réglage.
import { createSignal } from 'solid-js';
import { azertyFr } from './layouts/azertyFr';
import { qwertyUs } from './layouts/qwertyUs';

export type LayoutFamily = 'azertyFr' | 'qwertyUs';
const [layoutMap, setLayoutMap] = createSignal<Record<string, string>>(qwertyUs);
const [family, setFamily] = createSignal<LayoutFamily>('qwertyUs');
export { family as layoutFamily };

export function useStaticLayout(f: LayoutFamily | 'other') {
  const fam = f === 'azertyFr' ? 'azertyFr' : 'qwertyUs';
  setFamily(fam);
  setLayoutMap(fam === 'azertyFr' ? azertyFr : qwertyUs);
}

/** Tente la Keyboard Map API (contexte sécurisé requis : useHttpsScheme). */
export async function detectLayoutMap(): Promise<boolean> {
  const kb = (navigator as any).keyboard;
  if (!kb?.getLayoutMap) return false;
  try {
    const m: Map<string, string> = await kb.getLayoutMap();
    if (!m || m.size === 0) return false;
    const rec: Record<string, string> = {};
    m.forEach((v, k) => (rec[k] = v));
    setLayoutMap(rec);
    setFamily(rec.KeyQ === 'a' ? 'azertyFr' : 'qwertyUs');
    return true;
  } catch {
    return false;
  }
}

const NAMED: Record<string, string> = {
  Enter: 'Entrée', Escape: 'Échap', Space: 'Espace', Backspace: 'Retour', Delete: 'Suppr', Insert: 'Inser',
  Tab: 'Tab', ArrowUp: 'Haut', ArrowDown: 'Bas', ArrowLeft: 'Gauche', ArrowRight: 'Droite', PageUp: 'PgPréc',
  PageDown: 'PgSuiv', Home: 'Début', End: 'Fin', Pause: 'Pause', NumpadAdd: 'Num+', NumpadSubtract: 'Num-',
};

export function keyLabel(code: string): string {
  if (NAMED[code]) return NAMED[code];
  if (/^F\d+$/.test(code)) return code;
  if (code.startsWith('Key')) return code.slice(3);
  if (code.startsWith('Digit')) return code.slice(5);
  const ch = layoutMap()[code];
  if (ch) return ch.toUpperCase();
  return code;
}

/** "Ctrl+Shift+KeyP" -> "Ctrl+Shift+P" ; "Ctrl+Backquote" -> "Ctrl+²" en AZERTY. */
export function comboLabel(combo: string): string {
  return combo
    .split(' ')
    .map((chord) => {
      const parts = chord.split('+');
      const key = parts.pop()!;
      return [...parts, keyLabel(key)].join('+');
    })
    .join(', ');
}
