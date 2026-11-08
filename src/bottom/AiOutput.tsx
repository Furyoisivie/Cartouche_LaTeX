// SPDX-License-Identifier: GPL-3.0-or-later
// Sortie IA (AI-13) : flux des actions IA en arrière-plan (Expliquer, Corriger) quand l'assistant est masqué,
// avec "Continuer dans l'assistant". Réservé v1 : `claude -p`.
import { For, Show } from 'solid-js';
import { ai, setAi } from '../state/assistant';
import { fmtClock } from '../util/text';
import { MarkdownBlock } from '../assistant/Transcript';
import { runCommand } from '../palette/commandRegistry';

export function AiOutput() {
  return (
    <div class="ai-output">
      <Show when={ai.output.length} fallback={<p class="panel-empty">Les explications et corrections demandées quand l'assistant est masqué apparaissent ici.</p>}>
        <For each={ai.output}>
          {(o) => (
            <div class="aio">
              <div class="aio-h">
                <span class="num">{fmtClock(o.atMs)}</span>
                <span class="mdl">{o.model}</span>
                <span class="aio-t">{o.title}</span>
                <span class="grow" />
                <Show when={o.stats}><span class="num">{o.stats!.evalTokens} jetons{o.stats!.tokensPerSecond ? `, ${Math.round(o.stats!.tokensPerSecond)} jetons/s` : ''}</span></Show>
                <button class="lnk" onClick={() => {
                  setAi('turns', (t) => [...t,
                    { id: o.id + 'u', role: 'user', content: o.title, model: null, atMs: o.atMs, chips: [], stats: null, error: null, streaming: false, loadingModel: null, target: null },
                    { id: o.id + 'a', role: 'assistant', content: o.text, model: o.model, atMs: o.atMs, chips: [], stats: o.stats, error: o.error, streaming: false, loadingModel: null, target: null },
                  ]);
                  runCommand('ai.continueInAssistant');
                }}>Continuer dans l'assistant</button>
              </div>
              <Show when={o.error}><p class="turn-err">{o.error}</p></Show>
              <MarkdownBlock text={o.text} streaming={o.streaming} />
            </div>
          )}
        </For>
      </Show>
    </div>
  );
}
