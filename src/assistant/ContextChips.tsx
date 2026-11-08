// SPDX-License-Identifier: GPL-3.0-or-later
// Étiquettes de contexte (AI-08) : rectangles 20 px, rayon 2 px, filet --line-input ; clic = aperçu exact.
import { Show, createSignal } from 'solid-js';
import { Portal } from 'solid-js/web';
import { Icon } from '../components/Icon';
import type { ContextChip } from '../ipc/types';

const ICON: Record<ContextChip['kind'], string> = {
  file: 'file', selection: 'select', errors: 'alert', preamble: 'file', extraFile: 'file', kb: 'book',
};

const [preview, setPreview] = createSignal<{ title: string; text: string } | null>(null);
export const showChipPreview = (title: string, text: string) => setPreview({ title, text });

export function ChipView(props: { chip: ContextChip; preview?: string; on?: boolean; off?: boolean; disabled?: string; onToggle?: () => void; note?: string | null }) {
  return (
    <button
      class="chip"
      classList={{ on: !!props.on, off: !!props.off, dis: !!props.disabled }}
      title={props.disabled ?? (props.note ? `${props.chip.label} (${props.note})` : props.preview ? 'Voir le texte envoyé' : props.chip.label)}
      aria-pressed={props.onToggle ? !!props.on : undefined}
      disabled={!!props.disabled}
      onClick={(e) => {
        if (props.onToggle && !e.altKey) return props.onToggle();
        if (props.preview) setPreview({ title: props.chip.label, text: props.preview });
      }}
      onContextMenu={(e) => { if (props.preview) { e.preventDefault(); setPreview({ title: props.chip.label, text: props.preview }); } }}
    >
      <Icon name={ICON[props.chip.kind]} size={12} />
      {props.chip.label}
      <Show when={props.note}><span class="chip-note">{props.note}</span></Show>
    </button>
  );
}

export function ChipPreviewHost() {
  return (
    <Show when={preview()}>
      {(p) => (
        <Portal>
          <div class="modal-veil" onMouseDown={() => setPreview(null)} onKeyDown={(e) => e.key === 'Escape' && setPreview(null)}>
            <div class="modal wide" role="dialog" aria-label={`Contexte envoyé : ${p().title}`} onMouseDown={(e) => e.stopPropagation()}>
              <div class="modal-h">Contexte envoyé : {p().title}<span class="grow" /><span class="num">{p().text.length.toLocaleString('fr-FR')} caractères</span></div>
              <pre class="chip-preview">{p().text}</pre>
              <div class="modal-f"><button class="btn primary" autofocus onClick={() => setPreview(null)}>Fermer</button></div>
            </div>
          </div>
        </Portal>
      )}
    </Show>
  );
}
