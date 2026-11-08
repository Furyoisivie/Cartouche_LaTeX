// SPDX-License-Identifier: GPL-3.0-or-later
// Panneau "Développeur : Afficher les mesures" (UX 10.11, B12) : app_metrics_get + marques locales.
import { For, Show, createResource, onCleanup } from 'solid-js';
import { Portal } from 'solid-js/web';
import * as ipc from '../ipc/commands';
import { setApp } from '../state/app';
import { localMarks, longTaskCount } from '../util/perf';
import { fmtBytes } from '../util/text';

export default function Metrics() {
  const [snap, { refetch }] = createResource(() => ipc.appMetricsGet().catch(() => null));
  const t = setInterval(() => refetch(), 2000);
  onCleanup(() => clearInterval(t));
  const rel = (ms: number) => `${Math.round(ms - performance.timeOrigin)} ms`;
  return (
    <Portal>
      <div class="metrics" role="dialog" aria-label="Mesures">
        <div class="phead">Mesures<span class="grow" /><button class="lnk" onClick={() => setApp('metricsOpen', false)}>Fermer</button></div>
        <Show when={snap()}>
          {(s) => (
            <table class="det">
              <tbody>
                <tr><td>Compilation (dernière)</td><td class="num">{s().compile.lastDurationMs ?? '-'} ms, surcoût {s().compile.lastOverheadMs ?? '-'} ms</td></tr>
                <tr><td>SyncTeX médiane</td><td class="num">avant {s().synctex.medianForwardMs ?? '-'} ms, inverse {s().synctex.medianInverseMs ?? '-'} ms ({s().synctex.backend ?? 'aucun'})</td></tr>
                <tr><td>IA premier jeton</td><td class="num">{s().ai.lastFirstTokenMs ?? '-'} ms, {s().ai.lastTokensPerSecond ?? '-'} jetons/s</td></tr>
                <tr><td>Mémoire</td><td class="num">cœur {fmtBytes(s().memory.coreRssBytes)}, webview {s().memory.webviewRssBytes ? fmtBytes(s().memory.webviewRssBytes!) : '-'}, {s().memory.ptyCount} PTY</td></tr>
                <tr><td>Tâches longues (&gt; 50 ms)</td><td class="num">{longTaskCount()}</td></tr>
              </tbody>
            </table>
          )}
        </Show>
        <div class="metrics-marks">
          <For each={localMarks().slice(-14)}>{(m) => <div class="num"><span>{m.name}</span><span>{rel(m.atMs)}</span></div>}</For>
        </div>
      </div>
    </Portal>
  );
}
