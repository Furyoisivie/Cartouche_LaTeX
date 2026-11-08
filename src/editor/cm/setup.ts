// SPDX-License-Identifier: GPL-3.0-or-later
// Pile d'extensions CodeMirror 6 de l'éditeur (ED-01 à ED-04, ED-12).
// Les raccourcis applicatifs sont résolus par le répartiteur (src/keyboard/dispatcher.ts) ; CodeMirror ne
// garde ici que les touches de base, la complétion, le panneau de recherche et les champs de snippet.
import { closeBrackets, closeBracketsKeymap, completionKeymap } from '@codemirror/autocomplete';
import { defaultKeymap, history, indentWithTab } from '@codemirror/commands';
import { bracketMatching, codeFolding, foldGutter, indentOnInput, indentUnit } from '@codemirror/language';
import { lintGutter } from '@codemirror/lint';
import { highlightSelectionMatches, search } from '@codemirror/search';
import { EditorState, type Extension } from '@codemirror/state';
import {
  EditorView, crosshairCursor, drawSelection, dropCursor, highlightActiveLine, highlightActiveLineGutter,
  highlightSpecialChars, keymap, lineNumbers, rectangularSelection,
} from '@codemirror/view';
import { agentGutter } from './agentGutter';
import { changeHistoryField } from './changeHistory';
import { latexAutocompletion } from './completion';
import { scrollMarks } from './diagnostics';
import { diffSlot, ghostText, inlineEdit, languageSlot, readOnlySlot, tabSlot, wrapSlot } from './extensionSlots';
import { latexFolding } from './folding';
import { latexHighlighting } from './highlight';
import { bibLanguage, latexLanguage } from './latexLanguage';
import { envRenameSync } from './latexEdits';
import { syncClick, syncFlash } from './syncClick';
import { cartoucheTheme } from './theme';

/** Touches de base de CodeMirror, sans celles que le répartiteur gère (Ctrl+D, Ctrl+L, Alt+Haut...). */
const RESERVED = new Set([
  'Mod-d', 'Mod-l', 'Alt-ArrowUp', 'Alt-ArrowDown', 'Shift-Alt-ArrowUp', 'Shift-Alt-ArrowDown', 'Mod-/', 'Mod-[',
  'Mod-]', 'Mod-i', 'Mod-Enter', 'Mod-Shift-k', 'Mod-Alt-\\', 'Shift-Mod-\\', 'Mod-Shift-\\', 'Alt-l', 'Mod-u',
  'Alt-u', 'Mod-Alt-[', 'Mod-Alt-]', 'Ctrl-m', 'Shift-Mod-m', 'Mod-Shift-m', 'Alt-A', 'Shift-Alt-a',
]);
const baseKeymap = defaultKeymap.filter((b) => !b.key || !RESERVED.has(b.key));

const foldMarker = (open: boolean) => {
  const el = document.createElement('span');
  el.className = 'cm-foldChevron';
  el.innerHTML = open
    ? '<svg viewBox="0 0 10 10" width="10" height="10"><path d="M2 3l3 4 3-4" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>'
    : '<svg viewBox="0 0 10 10" width="10" height="10"><path d="M3 2l4 3-4 3" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>';
  return el;
};

export interface SetupOptions {
  rel: string;
  withHistory: boolean;
  readOnly: boolean;
  wrap: boolean;
  tabSize: number;
  insertSpaces: boolean;
  /** Écouteurs propres au tampon (dirty, rapports d'état, curseur) */
  extra: Extension[];
}

export function languageFor(rel: string): Extension {
  if (/\.bib$/i.test(rel)) return bibLanguage;
  if (/\.(tex|sty|cls|ltx|dtx|def|bbx|cbx|lbx)$/i.test(rel)) return latexLanguage;
  return [];
}

export function editorExtensions(o: SetupOptions): Extension[] {
  const unit = o.insertSpaces ? ' '.repeat(o.tabSize) : '\t';
  return [
    lineNumbers(),
    lintGutter({ hoverTime: 300 }),
    agentGutter,
    codeFolding({ placeholderText: '…' }),
    foldGutter({ markerDOM: foldMarker }),
    highlightActiveLineGutter(),
    highlightSpecialChars(),
    o.withHistory ? history() : [],
    drawSelection(),
    dropCursor(),
    EditorState.allowMultipleSelections.of(true),
    indentOnInput(),
    bracketMatching(),
    closeBrackets(),
    rectangularSelection({ eventFilter: (e) => e.altKey && (e.shiftKey || e.ctrlKey) }),
    crosshairCursor({ key: 'Alt' }),
    highlightActiveLine(),
    highlightSelectionMatches({ minSelectionLength: 2 }),
    search({ top: true }),
    latexAutocompletion(),
    latexHighlighting,
    latexFolding,
    envRenameSync,
    changeHistoryField,
    syncClick,
    syncFlash,
    scrollMarks,
    cartoucheTheme,
    languageSlot.of(languageFor(o.rel)),
    wrapSlot.of(o.wrap ? EditorView.lineWrapping : []),
    tabSlot.of([EditorState.tabSize.of(o.tabSize), indentUnit.of(unit)]),
    readOnlySlot.of([EditorState.readOnly.of(o.readOnly), EditorView.editable.of(true)]),
    diffSlot.of([]),
    ghostText.of([]),
    inlineEdit.of([]),
    keymap.of([...closeBracketsKeymap, ...completionKeymap, ...baseKeymap, indentWithTab]),
    EditorView.contentAttributes.of({ spellcheck: 'false', autocorrect: 'off', autocapitalize: 'off', 'aria-label': o.rel }),
    ...o.extra,
  ];
}
