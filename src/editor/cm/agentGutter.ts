// SPDX-License-Identifier: GPL-3.0-or-later
// Barre de gouttière 2 px --accent sur les lignes modifiées par un agent depuis l'ouverture (FS-08),
// avec l'infobulle "Modifié par claude, il y a 2 min".
import { RangeSet, StateEffect, StateField, type Extension, type Text } from '@codemirror/state';
import { GutterMarker, gutter } from '@codemirror/view';
import { fmtRelative } from '../../util/text';

class AgentMarker extends GutterMarker {
  constructor(readonly by: string, readonly atMs: number) {
    super();
  }
  eq(o: AgentMarker) {
    return o.by === this.by && o.atMs === this.atMs;
  }
  toDOM() {
    const el = document.createElement('div');
    el.className = 'cm-agentMark';
    el.title = `Modifié par ${this.by}, ${fmtRelative(this.atMs)}`;
    return el;
  }
}

export const markAgentLines = StateEffect.define<{ lines: number[]; by: string; atMs: number }>();
export const clearAgentLines = StateEffect.define<null>();

export const agentLinesField = StateField.define<RangeSet<AgentMarker>>({
  create: () => RangeSet.empty,
  update(set, tr) {
    set = set.map(tr.changes);
    for (const e of tr.effects) {
      if (e.is(clearAgentLines)) set = RangeSet.empty;
      if (e.is(markAgentLines)) {
        const m = new AgentMarker(e.value.by, e.value.atMs);
        const doc = tr.state.doc;
        const add = e.value.lines.filter((l) => l >= 1 && l <= doc.lines).map((l) => m.range(doc.line(l).from));
        set = set.update({ add, sort: true });
      }
    }
    return set;
  },
});

export const agentGutter: Extension = [
  agentLinesField,
  gutter({ class: 'cm-agentGutter', markers: (v) => v.state.field(agentLinesField) }),
];

/** Lignes (1-based, dans le nouveau texte) qui diffèrent entre deux versions : diff ligne à ligne simple. */
export function changedLines(oldDoc: Text, newDoc: Text): number[] {
  const a = oldDoc.toJSON();
  const b = newDoc.toJSON();
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let endA = a.length - 1;
  let endB = b.length - 1;
  while (endA >= start && endB >= start && a[endA] === b[endB]) { endA--; endB--; }
  const out: number[] = [];
  for (let i = start; i <= endB; i++) out.push(i + 1);
  return out;
}
