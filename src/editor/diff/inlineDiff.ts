// SPDX-License-Identifier: GPL-3.0-or-later
// Diff en ligne (ED-14) : @codemirror/merge `unifiedMergeView`, avec des contrôles de bloc conformes à la
// planche 1 (Accepter Alt+Y, Rejeter Alt+N) et des préfixes -/+ dans la gouttière.
import { getChunks, unifiedMergeView } from '@codemirror/merge';
import type { EditorState, Extension } from '@codemirror/state';

export function diffExtension(original: string, label: string): Extension {
  return unifiedMergeView({
    original,
    highlightChanges: true,
    gutter: true,
    syntaxHighlightDeletions: true,
    allowInlineDiffs: false,
    mergeControls: (type, action) => {
      const b = document.createElement('button');
      b.className = type === 'accept' ? 'btn primary' : 'btn';
      b.textContent = type === 'accept' ? 'Accepter' : 'Rejeter';
      const k = document.createElement('kbd');
      k.textContent = type === 'accept' ? 'Alt+Y' : 'Alt+N';
      b.append(k);
      b.addEventListener('mousedown', (e) => {
        e.preventDefault();
        action(e);
      });
      if (type === 'accept') {
        // Libellé "Proposé par ..." à gauche, puis Accepter et Rejeter à droite (planche 1)
        const frag = document.createElement('span');
        frag.className = 'hunk-accept';
        const who = document.createElement('span');
        who.className = 'hunk-who';
        who.textContent = label;
        const grow = document.createElement('span');
        grow.style.flex = '1';
        frag.append(who, grow, b);
        return frag;
      }
      return b;
    },
  });
}

export function chunkCount(state: EditorState): number {
  return getChunks(state)?.chunks.length ?? 0;
}
