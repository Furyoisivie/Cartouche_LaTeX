// SPDX-License-Identifier: GPL-3.0-or-later
// Ctrl+clic = SyncTeX avant (ED-03, SYN-07) ; l'ajout de curseur passe sur Ctrl+Alt+clic et Alt+clic.
// Repère inverse (SYN-09) : fond --accent-wash pleine largeur et filet de gouttière 1,2 s puis fondu 400 ms.
import { StateEffect, StateField, type Extension } from '@codemirror/state';
import { Decoration, EditorView, type DecorationSet } from '@codemirror/view';

export type SyncClickHandler = (view: EditorView, line: number, column: number, word: string | null) => void;
let handler: SyncClickHandler = () => {};
export function setSyncClickHandler(h: SyncClickHandler): void {
  handler = h;
}

export const syncClick: Extension = [
  EditorView.clickAddsSelectionRange.of((e) => e.altKey),
  EditorView.domEventHandlers({
    mousedown(e, view) {
      if (e.button !== 0 || !e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) return false;
      const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
      if (pos === null) return false;
      e.preventDefault();
      const line = view.state.doc.lineAt(pos);
      const wr = view.state.wordAt(pos);
      view.dispatch({ selection: { anchor: pos } });
      view.focus();
      handler(view, line.number, pos - line.from, wr ? view.state.sliceDoc(wr.from, wr.to) : null);
      return true;
    },
  }),
];

// ---- Repère inverse
const setFlash = StateEffect.define<{ line: number; fading: boolean } | null>();
const flashField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(deco, tr) {
    for (const e of tr.effects) {
      if (e.is(setFlash)) {
        if (!e.value) return Decoration.none;
        const l = tr.state.doc.line(Math.min(e.value.line, tr.state.doc.lines));
        return Decoration.set([Decoration.line({ class: 'cm-syncFlash' + (e.value.fading ? ' cm-fade' : '') }).range(l.from)]);
      }
    }
    return deco.map(tr.changes);
  },
  provide: (f) => EditorView.decorations.from(f),
});
export const syncFlash: Extension = flashField;

export function flashLine(view: EditorView, line: number, holdMs = 1200, reduceMotion = false): void {
  view.dispatch({ effects: setFlash.of({ line, fading: false }) });
  setTimeout(() => {
    if (reduceMotion) return view.dispatch({ effects: setFlash.of(null) });
    view.dispatch({ effects: setFlash.of({ line, fading: true }) });
    setTimeout(() => view.dispatch({ effects: setFlash.of(null) }), 420);
  }, reduceMotion ? 1600 : holdMs);
}
