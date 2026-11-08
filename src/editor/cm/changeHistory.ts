// SPDX-License-Identifier: GPL-3.0-or-later
// Positions des dernières modifications de l'utilisateur (Ctrl+H / Ctrl+Shift+H), remappées à chaque édition.
// La plus récente en tête ; 50 positions au plus, une par ligne.
import { StateField } from '@codemirror/state';

export const changeHistoryField = StateField.define<number[]>({
  create: () => [],
  update(list, tr) {
    if (!tr.docChanged) return list;
    let next = list.map((p) => tr.changes.mapPos(p));
    if (tr.isUserEvent('input') || tr.isUserEvent('delete')) {
      let pos = -1;
      tr.changes.iterChangedRanges((_fA, _tA, _fB, tB) => {
        pos = tB;
      });
      if (pos >= 0) {
        const line = tr.state.doc.lineAt(pos).number;
        next = [pos, ...next.filter((p) => tr.state.doc.lineAt(Math.min(p, tr.state.doc.length)).number !== line)].slice(0, 50);
      }
    }
    return next;
  },
});
export const changePositions = (state: import('@codemirror/state').EditorState) => state.field(changeHistoryField, false) ?? [];
