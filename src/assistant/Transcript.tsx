// SPDX-License-Identifier: GPL-3.0-or-later
// Transcription (AI-11) : tours sans bulles (filet 2 px), en-tête auteur + heure, Markdown incrémental par
// paragraphe terminé, caret fixe en fin de flux, suivi du défilement, "Aller à la fin", pied de statistiques.
// Composant réutilisable indépendant d'Ollama (3.7 : agents v2), alimenté par des tours.
import { For, Index, Match, Show, Switch, createEffect, createMemo, createSignal, onMount } from 'solid-js';
import { ai, regenerate, type Turn } from '../state/assistant';
import { S } from '../state/settings';
import { fmtBytes, fmtClock, fmtK, plural } from '../util/text';
import { loadMarkdown, renderCached, segment } from './markdown';
import { CodeBlock } from './CodeBlock';
import { ChipView } from './ContextChips';
import { openLink } from '../util/links';

const [mdReady, setMdReady] = createSignal(false);

/** Texte Markdown rendu par paragraphes terminés ; la fin en cours reste en texte brut. */
export function MarkdownBlock(props: { text: string; streaming: boolean; turn?: Turn }) {
  onMount(() => void loadMarkdown().then(() => setMdReady(true)));
  const segs = createMemo(() => segment(props.text, props.streaming));
  return (
    <div class="md" onClick={(e) => {
      const a = (e.target as HTMLElement).closest('a');
      if (a) { e.preventDefault(); void openLink(a.getAttribute('href') ?? ''); }
    }}>
      <Index each={segs()}>
        {(s, i) => (
          <Switch>
            <Match when={s().kind === 'code' && props.turn}>
              <CodeBlock code={s().text} lang={s().lang ?? ''} turn={props.turn!} done={s().done} />
            </Match>
            <Match when={s().kind === 'code'}>
              <pre class="md-pre">{s().text}</pre>
            </Match>
            <Match when={s().done && mdReady()}>
              <div class="md-p" innerHTML={renderCached(s().text) ?? ''} />
            </Match>
            <Match when={true}>
              <p class="md-raw">{s().text}<Show when={props.streaming && i === segs().length - 1}><span class="caret" /></Show></p>
            </Match>
          </Switch>
        )}
      </Index>
      <Show when={props.streaming && (!segs().length || segs()[segs().length - 1].done)}><p class="md-raw"><span class="caret" /></p></Show>
    </div>
  );
}

function TurnView(props: { t: Turn }) {
  const t = () => props.t;
  const ctxUsed = () => t().stats?.promptTokens ?? t().ctxTokens ?? 0;
  return (
    <div class="turn" classList={{ ai: t().role === 'assistant' }}>
      <div class="who">
        <Show when={t().role === 'assistant'} fallback={'Vous'}><span class="mdl">{t().model}</span></Show>
        <span class="t">{fmtClock(t().atMs)}</span>
      </div>
      <Show when={t().role === 'user' && t().chips.length}>
        <div class="chips"><For each={t().chips}>{(c, i) => <ChipView chip={c} preview={t().sentParts?.[i()]?.text} />}</For></div>
      </Show>
      <Show when={t().role === 'user' && t().droppedMessages}>
        <p class="turn-note">{plural(t().droppedMessages!, 'message ancien non envoyé', 'messages anciens non envoyés')} au modèle (contexte limité à {fmtK(S('ai.numCtx'))} jetons).</p>
      </Show>
      <Show when={t().loadingModel}>
        <p class="turn-loading"><span class="spin" />Chargement de {t().loadingModel!.model} en mémoire{t().loadingModel!.sizeBytes ? ` (${fmtBytes(t().loadingModel!.sizeBytes!)})` : ''}</p>
      </Show>
      <Show when={t().role === 'user'} fallback={
        <Show when={t().fix} fallback={<MarkdownBlock text={t().content} streaming={t().streaming} turn={t()} />}>
          <p class="turn-note">{t().streaming ? 'Préparation de la correction...' : 'Correction structurée reçue : ouverte en diff dans l\'éditeur.'}</p>
        </Show>
      }>
        <p class="user-text">{t().content}</p>
      </Show>
      <Show when={t().error}><p class="turn-err">{t().error}</p></Show>
      <Show when={t().role === 'assistant' && !t().streaming && (t().stats || t().error)}>
        <div class="stats">
          <Show when={t().stats}>
            <span>{t().stats!.evalTokens} jetons{t().stats!.tokensPerSecond ? `, ${Math.round(t().stats!.tokensPerSecond!)} jetons/s` : ''}, contexte {fmtK(ctxUsed())} / {fmtK(S('ai.numCtx'))}</span>
          </Show>
          <button onClick={() => void regenerate(t().id)}>Régénérer</button>
        </div>
      </Show>
    </div>
  );
}

export function Transcript() {
  let el!: HTMLDivElement;
  const [atBottom, setAtBottom] = createSignal(true);
  const follow = () => {
    if (atBottom()) requestAnimationFrame(() => (el.scrollTop = el.scrollHeight));
  };
  // Virtualisation simple au-delà de 200 tours : seuls les 200 derniers sont rendus, "Afficher plus" sinon.
  const [limit, setLimit] = createSignal(200);
  const turns = createMemo(() => ai.turns.slice(-limit()));
  // Suivi du flux tant que l'utilisateur est en bas
  createEffect(() => {
    void ai.turns.length;
    void ai.turns[ai.turns.length - 1]?.content;
    follow();
  });
  return (
    <div class="transcript-wrap">
      <div class="transcript" ref={el} aria-live="off" onScroll={() => setAtBottom(el.scrollTop + el.clientHeight >= el.scrollHeight - 24)}>
        <Show when={ai.turns.length > limit()}>
          <button class="lnk more-turns" onClick={() => setLimit((l) => l + 200)}>Afficher les tours précédents ({ai.turns.length - limit()})</button>
        </Show>
        <For each={turns()}>{(t) => <TurnView t={t} />}</For>
      </div>
      <Show when={!atBottom()}>
        <button class="btn to-end" onClick={() => { el.scrollTop = el.scrollHeight; setAtBottom(true); }}>Aller à la fin</button>
      </Show>
      <div class="sr-only" aria-live="polite">{ai.turns.length && !ai.requestId ? 'Réponse de l\'assistant terminée' : ''}</div>
    </div>
  );
}
