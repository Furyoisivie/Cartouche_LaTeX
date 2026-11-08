// SPDX-License-Identifier: GPL-3.0-or-later
// Répartiteur unique en phase de capture sur `window` (KEY-02).
// Choix d'implémentation : les raccourcis de portée `editor` sont résolus ici aussi, puis exécutés sur la vue
// CodeMirror focalisée (src/commands/edit.ts). Une seule table remappable sert donc à tout, et CodeMirror ne
// garde que ses touches de base (flèches, Entrée, Retour...). Le comportement visible est celui de KEY-02.
import { createSignal } from 'solid-js';
import type { KeybindingOverride, KeyScope } from '../ipc/types';
import { getCommand, runCommand } from '../palette/commandRegistry';
import { TEXSTUDIO_BINDINGS } from './defaults.texstudio';
import { vscodeBindings } from './defaults.vscode';
import { comboOf, isAltGrCharacter, isModifierOnly, splitChords, type Binding } from './keymap';
import { comboLabel } from './labels';
import { activeScopes, focusedScope, isTextField } from './scopes';

let bindings: Binding[] = TEXSTUDIO_BINDINGS;
const [bindingsVersion, setBindingsVersion] = createSignal(0);
export { bindingsVersion };

export function computeBindings(
  profile: 'texstudio' | 'vscode',
  overrides: KeybindingOverride[],
  keepTexstudioFormatting = true,
): Binding[] {
  const base = profile === 'vscode' ? vscodeBindings(keepTexstudioFormatting) : TEXSTUDIO_BINDINGS;
  const touched = new Set(overrides.map((o) => o.command));
  const kept = base.filter((b) => !touched.has(b.command));
  const added: Binding[] = [];
  for (const o of overrides) {
    if (o.key === null) continue;
    const def = base.find((b) => b.command === o.command);
    added.push({ command: o.command, key: o.key, when: o.when ?? def?.when ?? 'global', char: undefined });
  }
  return [...kept, ...added];
}

export function setBindings(b: Binding[]): void {
  bindings = b;
  setBindingsVersion((v) => v + 1);
}
export function currentBindings(): Binding[] {
  bindingsVersion();
  return bindings;
}
/** Premier raccourci actif d'une commande (affiché dans menus, palette et infobulles : KEY-06). */
export function shortcutFor(command: string): string | null {
  bindingsVersion();
  const b = bindings.find((x) => x.command === command);
  return b ? comboLabel(b.key) : null;
}
export function titleWithKey(title: string, command: string): string {
  const k = shortcutFor(command);
  return k ? `${title} (${k})` : title;
}

/** Combinaisons laissées au processus du terminal, sauf cette liste blanche (TRM-07). */
const TERMINAL_WHITELIST = new Set([
  'F1', 'F5', 'Shift+F5', 'F6', 'F7', 'Ctrl+Shift+KeyP', 'Ctrl+KeyP', 'Ctrl+Backquote', 'Ctrl+KeyJ', 'Ctrl+Tab',
  'Ctrl+Shift+Tab', 'Ctrl+F6', 'Ctrl+Shift+F6',
]);
/** Accélérateurs du navigateur toujours neutralisés (KEY-08, complément du plugin prevent-default). */
const BROWSER_ACCELERATORS = new Set([
  'F5', 'F7', 'Ctrl+KeyP', 'Ctrl+KeyR', 'Ctrl+KeyF', 'Ctrl+KeyJ', 'Ctrl+KeyG', 'Ctrl+Shift+KeyI', 'F3', 'Ctrl+KeyU',
  'Ctrl+Shift+KeyR', 'Shift+F5', 'Ctrl+F5', 'Ctrl+Equal', 'Ctrl+Minus', 'Ctrl+Digit0', 'Ctrl+KeyS', 'Ctrl+KeyO',
  'Ctrl+KeyN', 'Ctrl+KeyH', 'Ctrl+Shift+KeyO', 'Ctrl+KeyD', 'Alt+ArrowLeft', 'Alt+ArrowRight', 'F11', 'Ctrl+KeyW',
]);

const [pendingChord, setPendingChord] = createSignal<string | null>(null);
export { pendingChord };
let chordTimer: ReturnType<typeof setTimeout> | null = null;
const CHORD_MS = 1500;

/** Ne traiter que les raccourcis dont la touche produit le caractère attendu (Ctrl+/ sans Maj). */
function charOk(b: Binding, e: KeyboardEvent) {
  return !b.char || e.key === b.char;
}

export interface Resolution {
  binding: Binding | null;
  /** La combinaison est le début d'un accord */
  prefix: boolean;
}

export function resolve(combo: string, scopes: KeyScope[], e?: KeyboardEvent, chordPrefix: string | null = null): Resolution {
  const full = chordPrefix ? `${chordPrefix} ${combo}` : combo;
  for (const scope of scopes) {
    const cands = bindings.filter((b) => b.when === scope && !b.command.startsWith('v1.'));
    const exact = cands.find((b) => b.key === full && (!e || charOk(b, e)) && isRunnable(b.command));
    if (exact) return { binding: exact, prefix: false };
    if (!chordPrefix && cands.some((b) => splitChords(b.key).length > 1 && splitChords(b.key)[0] === combo)) {
      return { binding: null, prefix: true };
    }
  }
  return { binding: null, prefix: false };
}

function isRunnable(id: string) {
  const c = getCommand(id);
  return !!c && !c.disabled?.();
}

function onKeyDown(e: KeyboardEvent) {
  if (e.defaultPrevented || e.isComposing || e.keyCode === 229) return;
  if (isModifierOnly(e)) return;
  // KEY-04 : AltGr produit un caractère, il est tapé.
  if (isAltGrCharacter(e)) return;
  const combo = comboOf(e);
  const target = e.target as Element | null;
  const scope = focusedScope(target);
  const scopes = activeScopes(target);
  const prefix = pendingChord();

  if (scope === 'terminal' && !prefix) {
    // Le terminal reçoit tout sauf la liste blanche (et ses propres raccourcis de portée terminal).
    const own = resolve(combo, ['terminal'], e);
    if (own.binding) return fire(e, own.binding);
    if (!TERMINAL_WHITELIST.has(combo)) {
      if (BROWSER_ACCELERATORS.has(combo)) e.preventDefault();
      return;
    }
  }
  // Champs de saisie : pas de raccourcis sans modificateur ni de portée liste.
  const bare = !e.ctrlKey && !e.altKey && !e.metaKey && !/^F\d+$/.test(e.code) && e.code !== 'Escape';
  if (bare && (isTextField(target) || scope === 'editor') && !scopes.includes('diff')) {
    return;
  }

  const r = resolve(combo, scopes, e, prefix);
  if (prefix) {
    clearChord();
    if (r.binding) return fire(e, r.binding);
    e.preventDefault();
    e.stopPropagation();
    return;
  }
  if (r.prefix) {
    e.preventDefault();
    e.stopPropagation();
    setPendingChord(combo);
    chordTimer = setTimeout(clearChord, CHORD_MS);
    return;
  }
  if (r.binding) return fire(e, r.binding);
  if (BROWSER_ACCELERATORS.has(combo) && !isTextField(target)) e.preventDefault();
}

function fire(e: KeyboardEvent, b: Binding) {
  const res = runCommand(b.command, b.args);
  if (res === false) return; // la commande n'a rien fait : comportement natif conservé
  e.preventDefault();
  e.stopPropagation();
}

function clearChord() {
  if (chordTimer) clearTimeout(chordTimer);
  chordTimer = null;
  setPendingChord(null);
}

let installed = false;
export function installDispatcher(): void {
  if (installed) return;
  installed = true;
  window.addEventListener('keydown', onKeyDown, { capture: true });
  // Le menu contextuel natif du webview n'a pas sa place dans l'application (sauf champs de saisie).
  window.addEventListener('contextmenu', (e) => {
    if (!isTextField(e.target as Element)) e.preventDefault();
  });
}

/** Conflits pour l'éditeur de raccourcis (KEY-05) : même combinaison, même portée. */
export function conflictsFor(key: string, when: KeyScope, exceptCommand: string): Binding[] {
  return bindings.filter((b) => b.key === key && b.when === when && b.command !== exceptCommand);
}
