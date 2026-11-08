// SPDX-License-Identifier: GPL-3.0-or-later
// Profil "VS Code / Overleaf" : différences avec le profil TeXstudio (UX 9.5).
import type { Binding } from './keymap';
import { TEXSTUDIO_BINDINGS } from './defaults.texstudio';

/** Combinaisons retirées du profil TeXstudio dans le profil VS Code. */
const REMOVED: { command: string; key: string }[] = [
  { command: 'latex.newline', key: 'Ctrl+Enter' },
  { command: 'edit.deleteLine', key: 'Ctrl+KeyK' },
  { command: 'edit.replace', key: 'Ctrl+KeyR' },
  { command: 'edit.prevChange', key: 'Ctrl+KeyH' },
  { command: 'search.project', key: 'Ctrl+Alt+KeyF' },
  { command: 'math.dfrac', key: 'Ctrl+Shift+KeyF' },
  { command: 'v1.inlineEdit', key: 'Ctrl+Alt+KeyK' },
];

const ADDED: Binding[] = [
  { command: 'compile.build', key: 'Ctrl+Enter', when: 'editor' },
  { command: 'compile.build', key: 'Ctrl+Alt+KeyB', when: 'global' },
  { command: 'latex.newline', key: 'Shift+Enter', when: 'editor' },
  { command: 'edit.toggleComment', key: 'Ctrl+Slash', when: 'editor' },
  { command: 'edit.replace', key: 'Ctrl+KeyH', when: 'editor' },
  { command: 'search.project', key: 'Ctrl+Shift+KeyF', when: 'global' },
  { command: 'v1.inlineEdit', key: 'Ctrl+KeyK', when: 'editor' },
];

/** Préfixe Ctrl+L (LaTeX Workshop), actif seulement si la mise en forme TeXstudio n'est pas conservée. */
const LW_PREFIX: Binding[] = [
  { command: 'view.toggleSide', key: 'Ctrl+KeyB', when: 'global' },
  { command: 'latex.textbf', key: 'Ctrl+KeyL Ctrl+KeyB', when: 'editor' },
  { command: 'latex.textit', key: 'Ctrl+KeyL Ctrl+KeyI', when: 'editor' },
  { command: 'latex.emph', key: 'Ctrl+KeyL Ctrl+KeyE', when: 'editor' },
  { command: 'latex.texttt', key: 'Ctrl+KeyL Ctrl+KeyT', when: 'editor' },
  { command: 'latex.textsc', key: 'Ctrl+KeyL Ctrl+KeyC', when: 'editor' },
  { command: 'math.mathbf', key: 'Ctrl+KeyM Ctrl+KeyB', when: 'editor' },
  { command: 'math.mathbb', key: 'Ctrl+KeyM Ctrl+KeyD', when: 'editor' },
  { command: 'math.mathcal', key: 'Ctrl+KeyM Ctrl+KeyC', when: 'editor' },
  { command: 'math.mathrm', key: 'Ctrl+KeyM Ctrl+KeyR', when: 'editor' },
];

export function vscodeBindings(keepTexstudioFormatting: boolean): Binding[] {
  let base = TEXSTUDIO_BINDINGS.filter((x) => !REMOVED.some((r) => r.command === x.command && r.key === x.key));
  if (!keepTexstudioFormatting) {
    const lwKeys = new Set(['Ctrl+KeyB', 'Ctrl+KeyI', 'Ctrl+KeyL', 'Ctrl+KeyM']);
    base = base.filter((x) => !(lwKeys.has(x.key) && x.when === 'editor'));
    return [...base, ...ADDED, ...LW_PREFIX];
  }
  return [...base, ...ADDED];
}

/** Les 8 différences principales, pour le tableau comparatif de l'onboarding. */
export const PROFILE_DIFFS: { action: string; texstudio: string; vscode: string }[] = [
  { action: 'Compiler', texstudio: 'F5', vscode: 'F5, Ctrl+Entrée, Ctrl+Alt+B' },
  { action: 'Nouvelle ligne \\\\', texstudio: 'Ctrl+Entrée', vscode: 'Shift+Entrée' },
  { action: 'Commenter', texstudio: 'Ctrl+T', vscode: 'Ctrl+/ (Ctrl+: en AZERTY), Ctrl+T conservé' },
  { action: 'Supprimer la ligne', texstudio: 'Ctrl+K', vscode: 'Ctrl+Shift+K' },
  { action: 'Édition IA en ligne (v1)', texstudio: 'Ctrl+Alt+K', vscode: 'Ctrl+K' },
  { action: 'Remplacer', texstudio: 'Ctrl+R', vscode: 'Ctrl+H' },
  { action: 'Rechercher dans le projet', texstudio: 'Ctrl+Alt+F', vscode: 'Ctrl+Shift+F' },
  { action: 'Barre latérale', texstudio: 'Alt+0', vscode: 'Alt+0 (Ctrl+B si la mise en forme TeXstudio est décochée)' },
];
