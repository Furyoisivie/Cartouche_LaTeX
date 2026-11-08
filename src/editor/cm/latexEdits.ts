// SPDX-License-Identifier: GPL-3.0-or-later
// Insertions LaTeX et maths (ED-07), commentaires (ED-08), opérations de ligne et d'environnement (ED-09),
// renommage synchronisé \begin/\end (ED-10). Fonctions pures sur EditorState : testables sans vue.
import { snippet } from '@codemirror/autocomplete';
import { Annotation, EditorSelection, EditorState, type ChangeSpec, type Extension, type SelectionRange, type TransactionSpec, Transaction } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';

export type StateCommandSpec = (state: EditorState) => TransactionSpec | null;

/**
 * Enveloppe chaque sélection : `\cmd{sel}`. Sans sélection, le curseur est placé dans le premier argument et
 * les arguments vides suivants sont des champs de snippet (renvoyés dans `fields`).
 */
export interface WrapSpec { before: string; after: string; /** Arguments supplémentaires vides après le premier */ extraArgs?: number; }

export function wrapSelections(state: EditorState, spec: WrapSpec): { tr: TransactionSpec; emptyCursor: boolean } {
  let emptyCursor = false;
  const tr = state.changeByRange((range) => {
    const sel = state.sliceDoc(range.from, range.to);
    const extra = '{}'.repeat(spec.extraArgs ?? 0);
    const insert = spec.before + sel + spec.after + extra;
    if (range.empty) {
      emptyCursor = true;
      const cur = range.from + spec.before.length;
      return { changes: { from: range.from, to: range.to, insert }, range: EditorSelection.cursor(cur) };
    }
    const end = range.from + insert.length - (extra.length ? extra.length - 1 : 0);
    return {
      changes: { from: range.from, to: range.to, insert },
      range: extra.length ? EditorSelection.cursor(end) : EditorSelection.range(range.from + spec.before.length, range.from + spec.before.length + sel.length),
    };
  });
  return { tr: { ...tr, scrollIntoView: true, userEvent: 'input.latex' }, emptyCursor };
}

/** Retire les champs d'un gabarit et renvoie le texte et la position du premier champ. */
export function flattenTemplate(template: string, sel = ''): { text: string; cursor: number } {
  let cursor = -1;
  let out = '';
  let i = 0;
  const re = /\$\{(\d+)(?::([^}]*))?\}/g;
  for (let m = re.exec(template); m; m = re.exec(template)) {
    out += template.slice(i, m.index);
    const n = Number(m[1]);
    if (n === 1) {
      if (cursor < 0) cursor = out.length + (sel ? sel.length : 0);
      out += sel || (m[2] ?? '');
    } else {
      if (n === 0 && cursor < 0) cursor = out.length;
      out += m[2] ?? '';
    }
    i = m.index + m[0].length;
  }
  out += template.slice(i);
  return { text: out, cursor: cursor < 0 ? out.length : cursor };
}

/**
 * Insère un gabarit snippet CM6 (ED-07). Sélection unique : la sélection devient le premier argument et les
 * arguments suivants restent des champs (navigation Ctrl+Droite / Ctrl+Gauche puis Tab). Multi-sélection :
 * appliqué à chaque sélection, sans champs.
 */
export function applyTemplate(view: EditorView, template: string): boolean {
  const state = view.state;
  const ranges = state.selection.ranges;
  if (ranges.length === 1) {
    const r = ranges[0];
    const sel = state.sliceDoc(r.from, r.to);
    if (/[$#]\{/.test(sel)) {
      const f = flattenTemplate(template, sel);
      view.dispatch({ changes: { from: r.from, to: r.to, insert: f.text }, selection: EditorSelection.cursor(r.from + f.cursor), userEvent: 'input.latex' });
      return true;
    }
    // Avec sélection : le texte remplace ${1} ; le curseur va au champ suivant.
    const filled = sel ? template.replace(/\$\{1(?::[^}]*)?\}/, () => sel) : template;
    snippet(filled)({ state, dispatch: view.dispatch.bind(view) } as any, null, r.from, r.to);
    return true;
  }
  const tr = state.changeByRange((r) => {
    const sel = state.sliceDoc(r.from, r.to);
    const f = flattenTemplate(template, sel);
    return { changes: { from: r.from, to: r.to, insert: f.text }, range: EditorSelection.cursor(r.from + f.cursor) };
  });
  view.dispatch({ ...tr, userEvent: 'input.latex' });
  return true;
}

export const LATEX_TEMPLATES: Record<string, string> = {
  'latex.textbf': '\\textbf{${1}}${0}',
  'latex.textit': '\\textit{${1}}${0}',
  'latex.emph': '\\emph{${1}}${0}',
  'latex.texttt': '\\texttt{${1}}${0}',
  'latex.textsc': '\\textsc{${1}}${0}',
  'latex.textsf': '\\textsf{${1}}${0}',
  'latex.item': '\\item ${1}',
  'latex.newline': '\\\\\n${1}',
  'math.inline': '$${1}$${0}',
  'math.display': '\\[\n\t${1}\n\\]${0}',
  'math.subscript': '_{${1}}${0}',
  'math.superscript': '^{${1}}${0}',
  'math.frac': '\\frac{${1}}{${2}}${0}',
  'math.dfrac': '\\dfrac{${1}}{${2}}${0}',
  'math.sqrt': '\\sqrt{${1}}${0}',
  'math.left': '\\left(${1}\\right)${0}',
  'math.right': '\\right)',
  'math.equation': '\\begin{equation}\n\t${1}\n\\end{equation}${0}',
  'math.mathbf': '\\mathbf{${1}}${0}',
  'math.mathbb': '\\mathbb{${1}}${0}',
  'math.mathcal': '\\mathcal{${1}}${0}',
  'math.mathrm': '\\mathrm{${1}}${0}',
};

/** Ctrl+E : environnement ; le nom est le premier champ, la sélection le corps. */
export function environmentTemplate(name = 'env'): string {
  return `\\begin{\${1:${name}}}\n\t\${2}\n\\end{\${1:${name}}}\${0}`;
}

// ------------------------------------------------------------------ commentaires (ED-08)
function selectedLines(state: EditorState): number[] {
  const lines = new Set<number>();
  for (const r of state.selection.ranges) {
    const a = state.doc.lineAt(r.from).number;
    let b = state.doc.lineAt(r.to).number;
    if (b > a && state.doc.line(b).from === r.to) b--;
    for (let n = a; n <= b; n++) lines.add(n);
  }
  return [...lines].sort((x, y) => x - y);
}

/** Bascule `% ` : ajout si au moins une ligne n'est pas commentée, sinon retrait. */
export function toggleLatexComment(state: EditorState): TransactionSpec | null {
  const lines = selectedLines(state);
  const texts = lines.map((n) => state.doc.line(n));
  const nonEmpty = texts.filter((l) => l.text.trim() !== '');
  const target = nonEmpty.length ? nonEmpty : texts;
  const allCommented = target.every((l) => /^\s*%/.test(l.text));
  if (allCommented) return uncommentLines(state);
  const indent = Math.min(...target.map((l) => l.text.match(/^\s*/)![0].length));
  const changes: ChangeSpec[] = target.map((l) => ({ from: l.from + indent, insert: '% ' }));
  return { changes, userEvent: 'input.comment' };
}

export function uncommentLines(state: EditorState): TransactionSpec | null {
  const changes: ChangeSpec[] = [];
  for (const n of selectedLines(state)) {
    const l = state.doc.line(n);
    const m = l.text.match(/^(\s*)% ?/);
    if (m) changes.push({ from: l.from + m[1].length, to: l.from + m[0].length });
  }
  return changes.length ? { changes, userEvent: 'delete.comment' } : null;
}

// ------------------------------------------------------------------ ED-09
/** Alt+Entrée : ferme le dernier environnement ouvert non fermé au-dessus du curseur. */
export function closeLastEnvironment(state: EditorState): TransactionSpec | null {
  const pos = state.selection.main.head;
  const text = state.sliceDoc(0, pos).split('\n').map((l) => l.replace(/(^|[^\\])%.*$/, '$1')).join('\n');
  const stack: string[] = [];
  for (const m of text.matchAll(/\\(begin|end)\{([^}]+)\}/g)) {
    if (m[1] === 'begin') stack.push(m[2]);
    else {
      const i = stack.lastIndexOf(m[2]);
      if (i >= 0) stack.splice(i, 1);
    }
  }
  const name = stack.filter((n) => n !== 'document').pop();
  if (!name) return null;
  const line = state.doc.lineAt(pos);
  const atLineStart = line.text.slice(0, pos - line.from).trim() === '';
  const insert = (atLineStart ? '' : '\n') + `\\end{${name}}`;
  return { changes: { from: pos, insert }, selection: EditorSelection.cursor(pos + insert.length), userEvent: 'input.latex' };
}

/**
 * Alt+Suppr : supprime la commande sous le curseur en gardant son argument (`\textbf{x}` -> `x`), ou les deux
 * balises de l'environnement courant ; à défaut, le mot sous le curseur.
 */
export function deleteCommandKeepArg(state: EditorState): TransactionSpec | null {
  const pos = state.selection.main.head;
  const line = state.doc.lineAt(pos);
  const t = line.text;
  const col = pos - line.from;
  // Environnement : curseur sur une ligne \begin{x} ou \end{x}
  const be = t.match(/\\(begin|end)\{([^}]+)\}/);
  if (be && col >= (be.index ?? 0) && col <= (be.index ?? 0) + be[0].length) {
    const name = be[2];
    const doc = state.doc.toString();
    const lineStart = line.from;
    if (be[1] === 'begin') {
      const endIdx = findMatchingEnd(doc, lineStart + (be.index ?? 0), name);
      if (endIdx < 0) return null;
      const endLine = state.doc.lineAt(endIdx);
      return { changes: [lineDeletion(state, line.number), lineDeletion(state, endLine.number)], userEvent: 'delete.latex' };
    } else {
      const beginIdx = findMatchingBegin(doc, lineStart + (be.index ?? 0), name);
      if (beginIdx < 0) return null;
      const bLine = state.doc.lineAt(beginIdx);
      return { changes: [lineDeletion(state, bLine.number), lineDeletion(state, line.number)], userEvent: 'delete.latex' };
    }
  }
  // Commande avec argument
  for (const m of t.matchAll(/\\[a-zA-Z@]+\*?(?:\[[^\]]*\])?\{/g)) {
    const start = m.index ?? 0;
    const open = start + m[0].length - 1;
    let depth = 0;
    let close = -1;
    for (let i = open; i < t.length; i++) {
      if (t[i] === '{' && t[i - 1] !== '\\') depth++;
      else if (t[i] === '}' && t[i - 1] !== '\\' && --depth === 0) { close = i; break; }
    }
    if (close < 0) continue;
    if (col >= start && col <= close + 1) {
      return {
        changes: [{ from: line.from + start, to: line.from + open + 1 }, { from: line.from + close, to: line.from + close + 1 }],
        selection: EditorSelection.cursor(line.from + start),
        userEvent: 'delete.latex',
      };
    }
  }
  const w = state.wordAt(pos);
  if (w) return { changes: { from: w.from, to: w.to }, userEvent: 'delete.word' };
  return null;
}

function lineDeletion(state: EditorState, n: number): ChangeSpec {
  const l = state.doc.line(n);
  return l.number < state.doc.lines ? { from: l.from, to: l.to + 1 } : { from: Math.max(0, l.from - 1), to: l.to };
}
function findMatchingEnd(doc: string, from: number, name: string): number {
  const re = new RegExp(`\\\\(begin|end)\\{${escapeRe(name)}\\}`, 'g');
  re.lastIndex = from;
  let depth = 0;
  for (let m = re.exec(doc); m; m = re.exec(doc)) {
    depth += m[1] === 'begin' ? 1 : -1;
    if (depth === 0) return m.index;
  }
  return -1;
}
function findMatchingBegin(doc: string, endAt: number, name: string): number {
  const re = new RegExp(`\\\\(begin|end)\\{${escapeRe(name)}\\}`, 'g');
  const hits: { i: number; b: boolean }[] = [];
  for (let m = re.exec(doc); m && m.index <= endAt; m = re.exec(doc)) hits.push({ i: m.index, b: m[1] === 'begin' });
  let depth = 0;
  for (let k = hits.length - 1; k >= 0; k--) {
    depth += hits[k].b ? -1 : 1;
    if (depth === 0) return hits[k].i;
  }
  return -1;
}
const escapeRe = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** Alt+K : supprime jusqu'à la fin de la ligne. */
export function deleteToLineEnd(state: EditorState): TransactionSpec | null {
  const changes = state.selection.ranges.map((r) => ({ from: r.head, to: state.doc.lineAt(r.head).to }));
  return { changes, userEvent: 'delete.line' };
}

/** Ctrl+Shift+V : échappement des caractères spéciaux LaTeX. */
export function escapeLatex(text: string): string {
  return text.replace(/[\\%&_#${}~^]/g, (c) => {
    switch (c) {
      case '\\': return '\\textbackslash{}';
      case '~': return '\\textasciitilde{}';
      case '^': return '\\textasciicircum{}';
      default: return '\\' + c;
    }
  });
}

// ------------------------------------------------------------------ ED-10 : renommage synchronisé
const envSyncAnnot = Annotation.define<boolean>();
/**
 * Lorsqu'une transaction de l'utilisateur modifie le nom dans `\begin{x}` (ou `\end{x}`), la balise
 * correspondante est mise à jour dans la même transaction.
 */
export const envRenameSync: Extension = EditorState.transactionFilter.of((tr) => {
  if (!tr.docChanged || !tr.isUserEvent('input') && !tr.isUserEvent('delete')) return tr;
  if (tr.annotation(Transaction.remote) || tr.annotation(envSyncAnnot)) return tr;
  const startDoc = tr.startState.doc;
  let touched: { line: number } | null = null;
  let multiline = false;
  tr.changes.iterChangedRanges((fA, tA) => {
    const la = startDoc.lineAt(fA).number;
    const lb = startDoc.lineAt(tA).number;
    if (la !== lb) multiline = true;
    if (!touched) touched = { line: la };
    else if (touched.line !== la) multiline = true;
  });
  if (!touched || multiline) return tr;
  const before = startDoc.line((touched as { line: number }).line);
  const tagRe = /\\(begin|end)\{([^}]*)\}/;
  const mb = before.text.match(tagRe);
  if (!mb) return tr;
  const newLineNo = tr.changes.mapPos(before.from, 1);
  const afterLine = tr.newDoc.lineAt(newLineNo);
  const ma = afterLine.text.match(tagRe);
  if (!ma || ma[1] !== mb[1] || ma[2] === mb[2]) return tr;
  const oldName = mb[2];
  const newName = ma[2];
  const doc = startDoc.toString();
  const tagPos = before.from + (mb.index ?? 0);
  const otherPos = mb[1] === 'begin' ? findMatchingEnd(doc, tagPos, oldName) : findMatchingBegin(doc, tagPos, oldName);
  if (otherPos < 0 || otherPos === tagPos) return tr;
  const kind = mb[1] === 'begin' ? 'end' : 'begin';
  const nameFrom = otherPos + `\\${kind}{`.length;
  const nameTo = nameFrom + oldName.length;
  const mapped = { from: tr.changes.mapPos(nameFrom, 1), to: tr.changes.mapPos(nameTo, -1) };
  return [tr, { changes: { from: mapped.from, to: mapped.to, insert: newName }, sequential: true, annotations: envSyncAnnot.of(true) }];
});

// ------------------------------------------------------------------ aide aux tests
export function rangesText(state: EditorState): string[] {
  return state.selection.ranges.map((r: SelectionRange) => state.sliceDoc(r.from, r.to));
}
