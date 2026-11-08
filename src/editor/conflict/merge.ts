// SPDX-License-Identifier: GPL-3.0-or-later
// "Comparer et fusionner" (FS-09) : vue côte à côte @codemirror/merge entre le disque (à gauche, lecture seule)
// et le tampon (à droite, modifiable). Valider remplace le tampon par le résultat et adopte le hash disque.
import { MergeView } from '@codemirror/merge';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { latexLanguage } from '../cm/latexLanguage';
import { latexHighlighting } from '../cm/highlight';
import { cartoucheTheme } from '../cm/theme';

export function createMergeView(parent: HTMLElement, disk: string, mine: string, readOnlyBoth = false): MergeView {
  const base = [latexLanguage, latexHighlighting, cartoucheTheme, EditorView.lineWrapping];
  const ro = [EditorState.readOnly.of(true), EditorView.editable.of(false)];
  return new MergeView({
    parent,
    a: { doc: disk, extensions: [...base, ...ro] },
    b: { doc: mine, extensions: readOnlyBoth ? [...base, ...ro] : base },
    highlightChanges: true,
    gutter: true,
    revertControls: readOnlyBoth ? undefined : 'a-to-b',
    collapseUnchanged: { margin: 3, minSize: 6 },
  });
}
