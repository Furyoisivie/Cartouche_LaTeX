// SPDX-License-Identifier: GPL-3.0-or-later
// Édition, recherche et insertions LaTeX/maths exécutées sur la vue CodeMirror active (ED-03 à ED-11).
import { nextSnippetField, prevSnippetField, startCompletion } from '@codemirror/autocomplete';
import {
  addCursorAbove, addCursorBelow, copyLineDown, copyLineUp, cursorMatchingBracket, deleteLine, moveLineDown, moveLineUp,
  selectAll, selectLine,
} from '@codemirror/commands';
import { foldCode, unfoldCode } from '@codemirror/language';
import { nextDiagnostic, previousDiagnostic } from '@codemirror/lint';
import { findNext, findPrevious, openSearchPanel, selectNextOccurrence } from '@codemirror/search';
import { EditorSelection } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { registerCommands, type Command } from '../palette/commandRegistry';
import { activeView, redoActive, undoActive, navigate, cursor } from '../state/editors';
import {
  LATEX_TEMPLATES, applyTemplate, closeLastEnvironment, deleteCommandKeepArg, deleteToLineEnd, environmentTemplate,
  escapeLatex, toggleLatexComment, uncommentLines,
} from '../editor/cm/latexEdits';
import { requestCompletionMode } from '../editor/cm/completion';
import { changePositions } from '../editor/cm/changeHistory';
import { openPalette } from '../state/app';

type ViewCmd = (v: EditorView) => boolean | void;
const onView = (fn: ViewCmd) => () => {
  const v = activeView();
  if (!v || !v.hasFocus && !document.activeElement?.closest('.cm-editor')) {
    if (!v) return false;
  }
  const r = fn(v);
  return r === false ? false : true;
};
const stateCmd = (fn: (s: EditorView['state']) => ReturnType<typeof toggleLatexComment>) =>
  onView((v) => {
    const tr = fn(v.state);
    if (!tr) return true;
    v.dispatch(tr);
    return true;
  });

/** Sélectionne le mot, puis l'occurrence suivante en répétant (Ctrl+D, comportement TeXstudio + VS Code). */
function selectWordOrNext(v: EditorView): boolean {
  const sel = v.state.selection.main;
  if (sel.empty) {
    const w = v.state.wordAt(sel.head);
    if (w) v.dispatch({ selection: EditorSelection.create([...v.state.selection.ranges.filter((r) => r !== sel), EditorSelection.range(w.from, w.to)], v.state.selection.ranges.length - 1) });
    return true;
  }
  return selectNextOccurrence(v);
}

function cutLine(v: EditorView): boolean {
  const lines = new Set<number>();
  for (const r of v.state.selection.ranges) {
    if (!r.empty) continue;
    lines.add(v.state.doc.lineAt(r.head).number);
  }
  const sel = v.state.selection.ranges.filter((r) => !r.empty).map((r) => v.state.sliceDoc(r.from, r.to));
  const text = sel.length ? sel.join('\n') : [...lines].map((n) => v.state.doc.line(n).text).join('\n') + '\n';
  void navigator.clipboard?.writeText(text).catch(() => undefined);
  if (sel.length) v.dispatch(v.state.replaceSelection(''));
  else deleteLine(v);
  return true;
}

async function pasteAsLatex(v: EditorView): Promise<void> {
  let text = '';
  try {
    text = await navigator.clipboard.readText();
  } catch {
    return;
  }
  v.dispatch(v.state.replaceSelection(escapeLatex(text)));
}

/** Sélection de l'intérieur ou de l'extérieur des délimiteurs autour du curseur. */
function selectDelims(v: EditorView, inside: boolean): boolean {
  const pos = v.state.selection.main.head;
  const text = v.state.doc.toString();
  const pairs: Record<string, string> = { '{': '}', '[': ']', '(': ')' };
  let depth = 0;
  for (let i = pos - 1; i >= 0; i--) {
    const c = text[i];
    if ('}])'.includes(c) && text[i - 1] !== '\\') depth++;
    if ('{[('.includes(c) && text[i - 1] !== '\\') {
      if (depth === 0) {
        const close = pairs[c];
        let d = 0;
        for (let j = i + 1; j < text.length; j++) {
          if (text[j] === c && text[j - 1] !== '\\') d++;
          if (text[j] === close && text[j - 1] !== '\\') {
            if (d === 0) {
              v.dispatch({ selection: inside ? EditorSelection.range(i + 1, j) : EditorSelection.range(i, j + 1) });
              return true;
            }
            d--;
          }
        }
        return true;
      }
      depth--;
    }
  }
  return true;
}

let zoomDelta = 0;
export function editorZoom(dir: 1 | -1 | 0): void {
  zoomDelta = dir === 0 ? 0 : Math.max(-5, Math.min(19, zoomDelta + dir));
  import('../state/settings').then(({ S }) => {
    document.documentElement.style.setProperty('--ed-font-size', `${S('editor.fontSize') + zoomDelta}px`);
  });
}

export function registerEditCommands(): void {
  const ed = (id: string, title: string, run: () => unknown, category: Command['category'] = 'Édition', hidden = false): Command => ({
    id, title, category, run, hidden, disabled: () => (activeView() ? null : 'Aucun éditeur actif'),
  });
  const cmds: Command[] = [
    ed('edit.undo', 'Annuler', () => undoActive()),
    ed('edit.redo', 'Rétablir', () => redoActive()),
    ed('edit.pasteAsLatex', 'Coller comme LaTeX (échapper % & _ # $)', onView((v) => void pasteAsLatex(v))),
    ed('edit.selectAll', 'Tout sélectionner', onView(selectAll)),
    ed('edit.selectWordOrNext', 'Sélectionner le mot, puis l\'occurrence suivante', onView(selectWordOrNext)),
    ed('edit.selectLine', 'Sélectionner la ligne', onView(selectLine)),
    ed('edit.deleteLine', 'Supprimer la ligne', onView(deleteLine)),
    ed('edit.cutLine', 'Couper la ligne ou la sélection', onView(cutLine)),
    ed('edit.deleteToLineEnd', "Supprimer jusqu'à la fin de la ligne", stateCmd(deleteToLineEnd)),
    ed('edit.deleteCommandKeepArg', "Supprimer la commande (garder l'argument) ou les balises d'environnement", stateCmd(deleteCommandKeepArg)),
    ed('edit.toggleComment', 'Basculer le commentaire', stateCmd(toggleLatexComment)),
    ed('edit.uncomment', 'Décommenter', stateCmd(uncommentLines)),
    ed('edit.moveLineUp', 'Déplacer la ligne vers le haut', onView(moveLineUp)),
    ed('edit.moveLineDown', 'Déplacer la ligne vers le bas', onView(moveLineDown)),
    ed('edit.copyLineUp', 'Dupliquer la ligne vers le haut', onView(copyLineUp)),
    ed('edit.copyLineDown', 'Dupliquer la ligne vers le bas', onView(copyLineDown)),
    ed('edit.addCursorAbove', 'Ajouter un curseur au-dessus', onView(addCursorAbove)),
    ed('edit.addCursorBelow', 'Ajouter un curseur en dessous', onView(addCursorBelow)),
    ed('edit.fold', 'Replier le bloc', onView(foldCode)),
    ed('edit.unfold', 'Déplier le bloc', onView(unfoldCode)),
    ed('edit.matchingBracket', 'Aller à la parenthèse correspondante', onView(cursorMatchingBracket)),
    ed('edit.selectInsideDelims', "Sélectionner l'intérieur des délimiteurs", onView((v) => selectDelims(v, true))),
    ed('edit.selectOutsideDelims', "Sélectionner l'extérieur des délimiteurs", onView((v) => selectDelims(v, false))),
    ed('edit.find', 'Rechercher', onView(openSearchPanel)),
    ed('edit.findNext', 'Résultat suivant', onView(findNext)),
    ed('edit.findPrev', 'Résultat précédent', onView(findPrevious)),
    ed('edit.replace', 'Remplacer', onView((v) => {
      openSearchPanel(v);
      requestAnimationFrame(() => v.dom.querySelector<HTMLInputElement>('.cm-search input[name=replace]')?.focus());
    })),
    ed('edit.gotoLine', 'Aller à la ligne', () => { openPalette('line'); }),
    ed('edit.complete', 'Complétion', onView(startCompletion)),
    ed('edit.completeEnv', "Complétion d'environnement (paire \\begin...\\end)", onView((v) => {
      requestCompletionMode('envPair');
      startCompletion(v);
    })),
    ed('edit.completeWord', 'Complétion des mots du document', onView((v) => {
      requestCompletionMode('word');
      startCompletion(v);
    })),
    ed('edit.nextPlaceholder', 'Champ suivant', onView((v) => (nextSnippetField(v) ? true : false))),
    ed('edit.prevPlaceholder', 'Champ précédent', onView((v) => (prevSnippetField(v) ? true : false))),
    ed('edit.prevChange', 'Modification précédente', onView((v) => jumpChange(v, -1))),
    ed('edit.nextChange', 'Modification suivante', onView((v) => jumpChange(v, 1))),
    ed('edit.gotoDefinition', 'Aller à la définition (label, macro)', onView((v) => void gotoDefinition(v)), 'Navigation'),
    ed('problems.nextMarker', 'Marqueur suivant', onView(nextDiagnostic), 'Problèmes'),
    ed('problems.prevMarker', 'Marqueur précédent', onView(previousDiagnostic), 'Problèmes'),
    ed('latex.environment', 'Insérer un environnement \\begin...\\end', onView((v) => applyTemplate(v, environmentTemplate())), 'LaTeX'),
    ed('latex.closeEnv', 'Fermer le dernier environnement ouvert', stateCmd(closeLastEnvironment), 'LaTeX'),
    { id: 'nav.back', title: 'Position précédente', category: 'Navigation', run: () => void navigate(-1) },
    { id: 'nav.forward', title: 'Position suivante', category: 'Navigation', run: () => void navigate(1) },
  ];
  const TITLES: Record<string, [string, Command['category']]> = {
    'latex.textbf': ['Gras \\textbf{}', 'LaTeX'], 'latex.textit': ['Italique \\textit{}', 'LaTeX'],
    'latex.emph': ['Emphase \\emph{}', 'LaTeX'], 'latex.texttt': ['Machine à écrire \\texttt{}', 'LaTeX'],
    'latex.textsc': ['Petites capitales \\textsc{}', 'LaTeX'], 'latex.textsf': ['Sans empattement \\textsf{}', 'LaTeX'],
    'latex.item': ['\\item', 'LaTeX'], 'latex.newline': ['Nouvelle ligne \\\\', 'LaTeX'],
    'math.inline': ['Math en ligne $...$', 'Maths'], 'math.display': ['Math display \\[...\\]', 'Maths'],
    'math.subscript': ['Indice _{}', 'Maths'], 'math.superscript': ['Exposant ^{}', 'Maths'],
    'math.frac': ['\\frac{}{}', 'Maths'], 'math.dfrac': ['\\dfrac{}{}', 'Maths'], 'math.sqrt': ['\\sqrt{}', 'Maths'],
    'math.left': ['\\left( ... \\right)', 'Maths'], 'math.right': ['\\right)', 'Maths'],
    'math.equation': ['Environnement equation', 'Maths'], 'math.mathbf': ['\\mathbf{}', 'Maths'],
    'math.mathbb': ['\\mathbb{}', 'Maths'], 'math.mathcal': ['\\mathcal{}', 'Maths'], 'math.mathrm': ['\\mathrm{}', 'Maths'],
  };
  for (const [id, tpl] of Object.entries(LATEX_TEMPLATES)) {
    const [title, cat] = TITLES[id] ?? [id, 'LaTeX'];
    cmds.push(ed(id, title, onView((v) => applyTemplate(v, tpl)), cat));
  }
  registerCommands(cmds);
  void cursor;
}

/** Ctrl+H / Ctrl+Shift+H : position de modification précédente / suivante (TeXstudio). */
function jumpChange(v: EditorView, dir: 1 | -1): boolean {
  const list = changePositions(v.state);
  if (!list.length) return true;
  const head = v.state.selection.main.head;
  const cur = list.findIndex((p) => Math.abs(p - head) <= 1);
  let target: number;
  if (cur >= 0) target = list[Math.max(0, Math.min(list.length - 1, cur - dir))];
  else target = dir < 0 ? list[0] : list[list.length - 1];
  v.dispatch({ selection: EditorSelection.cursor(Math.min(target, v.state.doc.length)), scrollIntoView: true });
  return true;
}

async function gotoDefinition(v: EditorView): Promise<void> {
  const pos = v.state.selection.main.head;
  const line = v.state.doc.lineAt(pos);
  const before = line.text.slice(0, pos - line.from);
  const after = line.text.slice(pos - line.from);
  const ref = (before.match(/\\(?:c|C|eq|auto|page)?ref\{([^}]*)$/)?.[1] ?? '') + (after.match(/^([^}]*)\}/)?.[1] ?? '');
  const { outlineLabels } = await import('../state/project');
  const { openFile } = await import('../state/editors');
  if (ref) {
    const hit = outlineLabels().find((l) => l.label === ref.split(',')[0].trim());
    if (hit) await openFile(hit.rel, { line: hit.line });
    return;
  }
  const w = v.state.wordAt(pos);
  if (!w) return;
  const name = v.state.sliceDoc(w.from, w.to);
  const { fileList } = await import('../state/files');
  const ipc = await import('../ipc/commands');
  for (const f of fileList().filter((x) => /\.(sty|tex|cls)$/.test(x.rel))) {
    try {
      const fc = await ipc.fsReadFile({ rel: f.rel });
      const lines = fc.text.split('\n');
      const i = lines.findIndex((l) => new RegExp(`\\\\(?:re)?new(?:command|environment|tcolorbox|DocumentCommand)\\*?\\{?\\\\?${name}\\b`).test(l));
      if (i >= 0) return void openFile(f.rel, { line: i + 1 });
    } catch {
      /* fichier illisible */
    }
  }
}
