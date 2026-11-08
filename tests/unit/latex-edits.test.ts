// SPDX-License-Identifier: GPL-3.0-or-later
// ED-07 à ED-10 sur EditorState sans vue (7.5).
import { describe, expect, it } from 'vitest';
import { EditorSelection, EditorState } from '@codemirror/state';
import {
  LATEX_TEMPLATES, closeLastEnvironment, deleteCommandKeepArg, deleteToLineEnd, envRenameSync, escapeLatex, flattenTemplate,
  toggleLatexComment, uncommentLines,
} from '../../src/editor/cm/latexEdits';

const st = (doc: string, anchor: number, head = anchor, extra: unknown[] = []) =>
  EditorState.create({ doc, selection: EditorSelection.single(anchor, head), extensions: [EditorState.allowMultipleSelections.of(true), ...(extra as never[])] });
const apply = (s: EditorState, spec: ReturnType<typeof toggleLatexComment>) => (spec ? s.update(spec).state : s);

describe('gabarits d\'insertion (ED-07)', () => {
  it('sélection : devient le premier argument', () => {
    expect(flattenTemplate(LATEX_TEMPLATES['latex.textbf'], 'mot')).toEqual({ text: '\\textbf{mot}', cursor: 11 });
    expect(flattenTemplate(LATEX_TEMPLATES['math.frac'], 'a')).toEqual({ text: '\\frac{a}{}', cursor: 7 });
  });
  it('sans sélection : curseur dans le premier argument', () => {
    expect(flattenTemplate(LATEX_TEMPLATES['latex.emph'])).toEqual({ text: '\\emph{}', cursor: 6 });
    expect(flattenTemplate(LATEX_TEMPLATES['math.inline'])).toEqual({ text: '$$', cursor: 1 });
    expect(flattenTemplate(LATEX_TEMPLATES['math.equation']).text).toBe('\\begin{equation}\n\t\n\\end{equation}');
    expect(flattenTemplate(LATEX_TEMPLATES['math.left']).text).toBe('\\left(\\right)');
  });
  it('couvre toutes les insertions de la table UX 9.2', () => {
    for (const id of ['latex.textbf', 'latex.textit', 'latex.emph', 'latex.texttt', 'latex.textsc', 'latex.textsf', 'latex.item', 'latex.newline',
      'math.inline', 'math.display', 'math.subscript', 'math.superscript', 'math.frac', 'math.dfrac', 'math.sqrt', 'math.left', 'math.right', 'math.equation']) {
      expect(LATEX_TEMPLATES[id], id).toBeTruthy();
    }
  });
});

describe('commentaires (ED-08)', () => {
  it('Ctrl+T ajoute "% " si au moins une ligne n\'est pas commentée', () => {
    let s = st('a\n% b\nc', 0, 7);
    s = apply(s, toggleLatexComment(s));
    expect(s.doc.toString()).toBe('% a\n% % b\n% c');
  });
  it('Ctrl+T retire si toutes les lignes sont commentées ; Ctrl+U décommente', () => {
    let s = st('% a\n  % b', 0, 9);
    s = apply(s, toggleLatexComment(s));
    expect(s.doc.toString()).toBe('a\n  b');
    let u = st('%a\n% b', 0, 6);
    u = apply(u, uncommentLines(u));
    expect(u.doc.toString()).toBe('a\nb');
  });
});

describe('environnements et lignes (ED-09)', () => {
  it('Alt+Entrée ferme le dernier environnement ouvert', () => {
    const doc = '\\begin{itemize}\n\\item a\n\\begin{enumerate}\n\\item b\n\\end{enumerate}\n';
    let s = st(doc, doc.length);
    s = apply(s, closeLastEnvironment(s));
    expect(s.doc.toString().endsWith('\\end{itemize}')).toBe(true);
  });
  it('Alt+Suppr supprime la commande et garde l\'argument', () => {
    let s = st('du \\textbf{gras} ici', 6);
    s = apply(s, deleteCommandKeepArg(s));
    expect(s.doc.toString()).toBe('du gras ici');
  });
  it('Alt+Suppr sur \\begin supprime les deux balises', () => {
    let s = st('\\begin{center}\nx\n\\end{center}\ny', 2);
    s = apply(s, deleteCommandKeepArg(s));
    expect(s.doc.toString()).toBe('x\ny');
  });
  it('Alt+K supprime jusqu\'à la fin de la ligne', () => {
    let s = st('abc def\nz', 3);
    s = apply(s, deleteToLineEnd(s));
    expect(s.doc.toString()).toBe('abc\nz');
  });
  it('Ctrl+Shift+V échappe les caractères spéciaux', () => {
    expect(escapeLatex('50 % & a_b #1 $x$ {}')).toBe('50 \\% \\& a\\_b \\#1 \\$x\\$ \\{\\}');
    expect(escapeLatex('~^\\')).toBe('\\textasciitilde{}\\textasciicircum{}\\textbackslash{}');
  });
});

describe('renommage synchronisé (ED-10)', () => {
  it('modifier \\begin{x} met à jour \\end{x} dans la même transaction', () => {
    const doc = '\\begin{itemize}\n\\item a\n\\end{itemize}';
    let s = st(doc, 7, 7, [envRenameSync]);
    // remplace "itemize" par "enumerate" dans \begin (saisie utilisateur)
    s = s.update({ changes: { from: 7, to: 14, insert: 'enumerate' }, userEvent: 'input.type' }).state;
    expect(s.doc.toString()).toBe('\\begin{enumerate}\n\\item a\n\\end{enumerate}');
  });
  it('et inversement depuis \\end{x}', () => {
    const doc = '\\begin{center}\nx\n\\end{center}';
    let s = st(doc, 0, 0, [envRenameSync]);
    const at = doc.lastIndexOf('center');
    s = s.update({ changes: { from: at, to: at + 6, insert: 'flushleft' }, userEvent: 'input.type' }).state;
    expect(s.doc.toString()).toBe('\\begin{flushleft}\nx\n\\end{flushleft}');
  });
});
