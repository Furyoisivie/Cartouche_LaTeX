// SPDX-License-Identifier: GPL-3.0-or-later
// Bloc de code de l'assistant (AI-12) : en-tête (langage, cible), coloration identique à l'éditeur (CM6 en
// lecture seule, monté paresseusement), actions Appliquer en diff (primaire), Insérer, Remplacer, Copier.
import { Show, createEffect, createSignal, onCleanup, onMount } from 'solid-js';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { Icon } from '../components/Icon';
import { openMenu } from '../components/Menu';
import { latexLanguage } from '../editor/cm/latexLanguage';
import { latexHighlighting } from '../editor/cm/highlight';
import { cartoucheTheme } from '../editor/cm/theme';
import { applyInDiff, insertCode, replaceSelection } from '../commands/ai';
import type { Turn } from '../state/assistant';
import { basename } from '../util/text';

const MAX_LINES = 8;

export function CodeBlock(props: { code: string; lang: string; turn: Turn; done: boolean }) {
  let host!: HTMLDivElement;
  let view: EditorView | null = null;
  const [expanded, setExpanded] = createSignal(false);
  const lines = () => props.code.split('\n').length;
  const isLatex = () => /^(latex|tex|)$/i.test(props.lang);
  onMount(() => {
    // Montage différé : après la trame courante, pour ne pas ralentir le flux
    requestAnimationFrame(() => {
      view = new EditorView({
        parent: host,
        state: EditorState.create({
          doc: props.code,
          extensions: [isLatex() ? latexLanguage : [], latexHighlighting, cartoucheTheme, EditorState.readOnly.of(true), EditorView.editable.of(false), EditorView.lineWrapping],
        }),
      });
    });
  });
  // Mise à jour du contenu pendant le flux
  createEffect(() => {
    const code = props.code;
    if (view && view.state.doc.toString() !== code) view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: code } });
  });
  onCleanup(() => view?.destroy());
  const target = () => {
    const t = props.turn.target;
    return t ? `remplace l.${t.fromLine} à ${t.toLine} de ${basename(t.rel)}` : null;
  };
  return (
    <div class="cblock" classList={{ collapsed: !expanded() && lines() > MAX_LINES }}>
      <div class="ch"><b>{props.lang || 'texte'}</b><Show when={target()}><span>{target()}</span></Show></div>
      <div class="cb-host" ref={host} style={{ 'max-height': !expanded() && lines() > MAX_LINES ? `${MAX_LINES * 17 + 12}px` : undefined }} />
      <Show when={lines() > MAX_LINES}>
        <button class="more" onClick={() => setExpanded(!expanded())}>{expanded() ? 'Réduire' : `${lines() - MAX_LINES} lignes de plus`}</button>
      </Show>
      <div class="ca">
        <button class="btn primary" disabled={!props.done} onClick={() => void applyInDiff(props.code, props.turn)}>Appliquer en diff</button>
        <button class="btn" disabled={!props.done} onClick={() => insertCode(props.code)}>Insérer</button>
        <span class="grow" />
        <button class="ibtn" title="Copier" onClick={() => void navigator.clipboard?.writeText(props.code)}><Icon name="copy" size={13} /></button>
        <button class="ibtn" title="Remplacer la sélection, autres actions" onClick={(e) => openMenu([
          { label: 'Remplacer la sélection', run: () => replaceSelection(props.code) },
          { label: 'Insérer au curseur', run: () => insertCode(props.code) },
          { label: 'Copier', run: () => void navigator.clipboard?.writeText(props.code) },
        ], e.currentTarget)}>
          <Icon name="more" size={13} />
        </button>
      </div>
    </div>
  );
}
