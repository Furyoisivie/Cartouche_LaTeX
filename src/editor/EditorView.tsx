// SPDX-License-Identifier: GPL-3.0-or-later
// Zone d'édition : un ou deux groupes (scission verticale ou horizontale, ED-06) avec séparateur.
import { Show, createSignal } from 'solid-js';
import { EditorGroup } from './EditorGroup';
import { editors } from '../state/editors';
import { Splitter } from '../shell/Splitter';

export function EditorArea() {
  const [frac, setFrac] = createSignal(0.5);
  let box!: HTMLDivElement;
  const vertical = () => editors.splitDir === 'vertical';
  return (
    <div
      class="editor-area"
      ref={box}
      classList={{ split: editors.groups.length > 1, horizontal: !vertical() }}
      style={editors.groups.length > 1 ? { [vertical() ? 'grid-template-columns' : 'grid-template-rows']: `${frac()}fr 1px ${1 - frac()}fr` } : undefined}
      data-zone="editor"
    >
      <EditorGroup index={0} />
      <Show when={editors.groups.length > 1}>
        <Splitter
          dir={vertical() ? 'col' : 'row'}
          onDrag={(d) => {
            const r = box.getBoundingClientRect();
            const size = vertical() ? r.width : r.height;
            setFrac((f) => Math.max(0.2, Math.min(0.8, f + d / size)));
          }}
          onReset={() => setFrac(0.5)}
          label="Redimensionner les groupes d'éditeur"
        />
        <EditorGroup index={1} />
      </Show>
    </div>
  );
}
