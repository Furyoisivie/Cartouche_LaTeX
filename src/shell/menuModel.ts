// SPDX-License-Identifier: GPL-3.0-or-later
// Modèle des menus textuels de la barre de titre (Fichier ... Aide), construits depuis le registre de
// commandes : libellé, raccourci courant (KEY-06), disponibilité.
import type { MenuItem } from '../components/Menu';
import { getCommand, runCommand } from '../palette/commandRegistry';
import { shortcutFor } from '../keyboard/dispatcher';
import { project } from '../state/project';
import { S } from '../state/settings';
import { layout, PRESET_LABELS, type Preset } from '../state/layout';
import { term } from '../state/terminal';

const c = (id: string, label?: string, access?: string): MenuItem => {
  const cmd = getCommand(id);
  const reason = cmd?.disabled?.() ?? null;
  return { label: label ?? cmd?.title ?? id, hint: shortcutFor(id), run: () => runCommand(id, undefined, { track: true }), disabled: reason ?? false, access };
};
const sep: MenuItem = { separator: true };

export interface TopMenu { label: string; access: string; items: () => MenuItem[]; }

export const MENUS: TopMenu[] = [
  {
    label: 'Fichier', access: 'F',
    items: () => [
      c('file.new', 'Nouveau fichier', 'N'), c('file.open', 'Ouvrir un fichier...', 'O'), c('file.openFolder', 'Ouvrir un dossier...', 'D'),
      {
        label: 'Projets récents', access: 'R',
        submenu: project.recent.length
          ? project.recent.map((r) => ({ label: r.name, detail: r.path, disabled: r.exists ? false : 'Dossier introuvable', run: () => import('../commands/file').then((m) => m.openProject(r.path, { askIfOpen: true })) }))
          : [{ label: 'Aucun projet récent', disabled: true }],
      },
      sep, c('file.save', 'Enregistrer', 'E'), c('file.saveAs', 'Enregistrer sous...'), c('file.saveAll', 'Tout enregistrer', 'T'),
      sep, c('file.setRoot'), c('file.autoRoot'), sep, c('file.closeTab', "Fermer l'onglet"), c('file.reopenClosed'),
      c('file.closeProject', 'Fermer le projet'), sep, c('app.settings', 'Réglages', 'G'), sep, c('app.quit', 'Quitter', 'Q'),
    ],
  },
  {
    label: 'Édition', access: 'É',
    items: () => [
      c('edit.undo', 'Annuler'), c('edit.redo', 'Rétablir'), sep, c('edit.pasteAsLatex', 'Coller comme LaTeX'),
      c('edit.selectAll'), c('edit.selectWordOrNext', 'Sélectionner le mot suivant'), c('edit.selectLine'), sep,
      c('edit.deleteLine'), c('edit.cutLine'), c('edit.deleteToLineEnd'), c('edit.deleteCommandKeepArg', 'Supprimer la commande ou les balises'), sep,
      c('edit.toggleComment'), c('edit.uncomment'), c('edit.moveLineUp'), c('edit.moveLineDown'), c('edit.copyLineDown', 'Dupliquer la ligne'), sep,
      c('edit.find', 'Rechercher'), c('edit.replace', 'Remplacer'), c('search.project'), c('edit.gotoLine'), c('palette.symbols'), sep,
      c('edit.fold'), c('edit.unfold'), c('edit.matchingBracket'),
    ],
  },
  {
    label: 'Affichage', access: 'A',
    items: () => [
      c('palette.commands', 'Palette de commandes'), c('palette.quickOpen'), sep,
      c('view.sideFiles', 'Fichiers'), c('view.sideOutline', 'Structure'), c('view.sideSearch', 'Rechercher'), c('view.toggleSide', 'Barre latérale'),
      c('view.toggleBottom', 'Panneau bas'), c('view.problems', 'Problèmes'), c('view.log', 'Journal'), sep,
      {
        label: 'Assistant', submenu: [
          { label: 'Automatique (colonne à partir de 1400 px)', checked: S('layout.assistantMode') === 'auto', run: () => runCommand('view.assistantAuto') },
          { label: 'Colonne', checked: S('layout.assistantMode') === 'column', run: () => runCommand('view.assistantColumn') },
          { label: 'Onglet du dock', checked: S('layout.assistantMode') === 'tab', run: () => runCommand('view.assistantTab') },
          { label: 'Masqué', checked: S('layout.assistantMode') === 'hidden', run: () => runCommand('view.assistantHidden') },
        ],
      },
      {
        label: 'Disposition', submenu: (Object.keys(PRESET_LABELS) as Preset[]).map((p) => ({ label: PRESET_LABELS[p], checked: layout.preset === p, run: () => runCommand(`layout.${p}`) })),
      },
      c('view.split'), c('view.splitDown'), c('view.unsplit'), sep, c('view.focusMode'), c('view.fullscreen'), sep,
      c('view.zoomIn'), c('view.zoomOut'), c('view.zoomReset'), sep, c('view.toggleTheme'), c('view.toggleRulers'), sep, c('view.metrics'),
    ],
  },
  {
    label: 'LaTeX', access: 'L',
    items: () => [
      c('latex.environment', 'Environnement \\begin...\\end'), c('latex.closeEnv'), c('latex.item'), sep,
      c('latex.textbf'), c('latex.textit'), c('latex.emph'), c('latex.texttt'), c('latex.textsc'), c('latex.textsf'), sep,
      c('latex.newline'), c('edit.complete'), c('edit.completeEnv'),
    ],
  },
  {
    label: 'Maths', access: 'M',
    items: () => [
      c('math.inline'), c('math.display'), c('math.equation'), sep, c('math.subscript'), c('math.superscript'),
      c('math.frac'), c('math.dfrac'), c('math.sqrt'), c('math.left'), c('math.right'),
    ],
  },
  {
    label: 'Compiler', access: 'C',
    items: () => [
      c('compile.build'), c('compile.buildNoView'), c('compile.bibliography'), c('compile.cancel'), sep,
      { label: "Compilation automatique : à l'enregistrement", checked: S('compile.autoMode') === 'onSave', run: () => runCommand('compile.autoOnSave') },
      { label: 'Après une pause de frappe, enregistre automatiquement', checked: S('compile.autoMode') === 'idle', run: () => runCommand('compile.autoIdle') },
      { label: 'Compilation automatique désactivée', checked: S('compile.autoMode') === 'off', run: () => runCommand('compile.autoOff') },
      sep, c('compile.clean'), sep, c('problems.next'), c('problems.prev'), sep, c('synctex.forward'),
      { label: 'Suivre le curseur dans le PDF', checked: S('pdf.followCursor'), run: () => runCommand('synctex.toggleFollow') },
    ],
  },
  {
    label: 'Terminal', access: 'T',
    items: () => [
      c('terminal.toggle', 'Basculer le terminal'), c('terminal.new', 'Nouveau terminal'), sep,
      ...term.profiles.map((p) => ({
        label: p.label, disabled: p.available ? false : (p.unavailableReason ?? 'Introuvable'),
        run: () => import('../commands/terminal').then((m) => m.newTerminal(p.id)),
        submenu: p.submenu.length ? [
          { label: p.label, run: () => import('../commands/terminal').then((m) => m.newTerminal(p.id)) },
          ...p.submenu.map((s) => ({ label: s.label, run: () => import('../commands/terminal').then((m) => m.newTerminal(p.id, s.args)) })),
        ] : undefined,
      })),
      sep, c('terminal.close'), c('terminal.toRight', layout.terminalInDock ? 'Terminal dans le panneau bas' : 'Terminal à droite'),
    ],
  },
  {
    label: 'IA', access: 'I',
    items: () => [
      c('ai.open', "Ouvrir l'assistant"), c('ai.newConversation'), c('ai.stop'), sep, c('ai.explainCurrent'), c('ai.fixCurrent'), sep,
      c('diff.acceptAll'), c('diff.rejectAll'), sep, c('view.aiOutput', 'Sortie IA'),
      { label: 'Ghost text FIM (v1)', disabled: 'Disponible en v1' }, { label: 'Édition IA en ligne (v1)', hint: 'Ctrl+Alt+K', disabled: 'Disponible en v1' },
    ],
  },
  {
    label: 'Aide', access: 'd',
    items: () => [c('help.checkEnv'), c('help.shortcuts'), c('palette.commands', 'Toutes les commandes'), sep, c('help.about')],
  },
];
