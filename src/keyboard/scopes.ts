// SPDX-License-Identifier: GPL-3.0-or-later
// Portées actives (KEY-02) : diff > completion > portée du composant focalisé > global.
import type { KeyScope } from '../ipc/types';

type ScopeProbe = () => boolean;
const dynamic: { scope: KeyScope; active: ScopeProbe }[] = [];

/** Les portées `diff` et `completion` sont posées par l'éditeur (diff proposé, liste de complétion ouverte). */
export function registerDynamicScope(scope: KeyScope, active: ScopeProbe): void {
  dynamic.push({ scope, active });
}

/** Portée du composant focalisé, lue sur l'attribut `data-scope` le plus proche. */
export function focusedScope(el: Element | null = document.activeElement): KeyScope | null {
  let n: Element | null = el;
  while (n && n !== document.body) {
    const s = (n as HTMLElement).dataset?.scope as KeyScope | undefined;
    if (s) {
      // Dans l'éditeur, seule la zone de texte CodeMirror est de portée `editor` (pas les champs du panneau
      // de recherche, qui gardent leur comportement natif).
      if (s === 'editor' && el && !(el as HTMLElement).closest?.('.cm-content')) return null;
      return s;
    }
    n = n.parentElement;
  }
  return null;
}

export function activeScopes(el: Element | null = document.activeElement): KeyScope[] {
  const out: KeyScope[] = [];
  const f = focusedScope(el);
  for (const d of dynamic) if ((f === 'editor' || d.scope === 'diff') && d.active()) out.push(d.scope);
  if (f) out.push(f);
  out.push('global');
  return [...new Set(out)];
}

export const isTextField = (el: Element | null) =>
  !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || (el as HTMLElement).isContentEditable);
