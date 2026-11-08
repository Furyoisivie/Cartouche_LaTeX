// SPDX-License-Identifier: GPL-3.0-or-later
// Enregistrement de toutes les commandes nommées (identifiants stables, PAL-03).
import { registerCommands } from '../palette/commandRegistry';
import { registerAiCommands } from './ai';
import { registerCompileCommands } from './compile';
import { registerEditCommands } from './edit';
import { registerFileCommands } from './file';
import { registerTerminalCommands } from './terminal';
import { registerViewCommands } from './view';
import { registerPdfCommands } from './pdf';
import { acceptAll, acceptHunk, hasDiff as viewHasDiff, nextHunk, prevHunk, rejectAll, rejectHunk } from '../editor/diff/DiffController';
import { activeView } from '../state/editors';
import { setApp } from '../state/app';

export function registerAllCommands(): void {
  registerFileCommands();
  registerEditCommands();
  registerCompileCommands();
  registerViewCommands();
  registerTerminalCommands();
  registerAiCommands();
  registerPdfCommands();
  const hasDiff = () => (viewHasDiff(activeView()) ? null : 'Aucun diff en cours');
  registerCommands([
    { id: 'diff.acceptHunk', title: 'Diff : accepter le bloc', category: 'Diff', run: () => acceptHunk(activeView()), disabled: hasDiff },
    { id: 'diff.rejectHunk', title: 'Diff : rejeter le bloc', category: 'Diff', run: () => rejectHunk(activeView()), disabled: hasDiff },
    { id: 'diff.nextHunk', title: 'Diff : bloc suivant', category: 'Diff', run: () => nextHunk(activeView()), disabled: hasDiff },
    { id: 'diff.prevHunk', title: 'Diff : bloc précédent', category: 'Diff', run: () => prevHunk(activeView()), disabled: hasDiff },
    { id: 'diff.acceptAll', title: 'Diff : tout accepter', category: 'Diff', run: () => acceptAll(activeView()), disabled: hasDiff },
    { id: 'diff.rejectAll', title: 'Diff : tout rejeter et fermer', category: 'Diff', run: () => rejectAll(activeView()), disabled: hasDiff },
    { id: 'help.checkEnv', title: "Vérifier l'environnement", category: 'Aide', run: () => setApp({ screen: 'onboarding', onboardingForce: true }) },
    { id: 'help.shortcuts', title: 'Raccourcis clavier', category: 'Aide', run: () => import('../state/editors').then((m) => { m.openSpecialTab(m.SETTINGS_TAB); location.hash = 'keybindings'; }) },
    { id: 'help.about', title: 'À propos de Cartouche', category: 'Aide', run: () => import('../components/Dialog').then((m) => m.ask('À propos', 'Cartouche 0.1.0, IDE LaTeX de bureau. Licence GPL-3.0-or-later, sans aucune garantie. Polices IBM Plex (Copyright 2017 IBM Corp., SIL Open Font License 1.1), icônes Lucide (ISC), CodeMirror, PDF.js, xterm.js. Textes complets des licences dans le dossier « licenses » de l\'installation (LICENSE.txt, THIRD_PARTY_NOTICES.md, OFL-IBM-Plex.txt).', [{ id: 'ok', label: 'Fermer', primary: true }])) },
  ]);
}
