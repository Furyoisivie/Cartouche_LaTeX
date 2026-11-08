// SPDX-License-Identifier: GPL-3.0-or-later
// Panneau bas (UX 3.7) : Terminal, Problèmes (compteur), Journal, Sortie IA ; agrandir, masquer (Ctrl+J).
// Chaque onglet n'est monté qu'au premier affichage (le terminal reste monté ensuite pour garder xterm).
import { Show, createSignal, createEffect } from 'solid-js';
import { Icon } from '../components/Icon';
import { layout, setLayout, type BottomTab } from '../state/layout';
import { compile as cstate } from '../state/compile';
import { problems } from '../state/diagnostics';
import { titleWithKey } from '../keyboard/dispatcher';
import { Problems } from './Problems';
import { LogView } from './LogView';
import { AiOutput } from './AiOutput';
import { TerminalPanel } from '../terminal/TerminalPanel';
import { ai } from '../state/assistant';

export function BottomPanel() {
  const [mounted, setMounted] = createSignal<Record<BottomTab, boolean>>({ terminal: false, problems: false, log: false, ai: false });
  createEffect(() => {
    const t = layout.bottomTab;
    if (layout.bottomOpen && !mounted()[t]) setMounted((m) => ({ ...m, [t]: true }));
  });
  const tab = (id: BottomTab, label: string, count?: () => number) => (
    <button class="btab" classList={{ on: layout.bottomTab === id }} role="tab" aria-selected={layout.bottomTab === id} onClick={() => setLayout('bottomTab', id)}>
      {label}
      <Show when={count && count()}><span class="cnt num">{count!()}</span></Show>
    </button>
  );
  return (
    <section class="bottom" aria-label="Panneau inférieur" data-zone="bottom">
      <div class="phead" role="tablist">
        <Show when={!layout.terminalInDock}>{tab('terminal', 'Terminal')}</Show>
        {tab('problems', 'Problèmes', () => problems.list.length)}
        {tab('log', 'Journal')}
        {tab('ai', 'Sortie IA', () => ai.output.filter((o) => o.streaming).length)}
        <span class="grow" />
        <Show when={cstate.running && layout.bottomTab === 'log'}><span class="live-pill">en direct</span></Show>
        <button class="ibtn" title={layout.bottomMax ? 'Restaurer le panneau' : 'Agrandir le panneau'} onClick={() => setLayout('bottomMax', !layout.bottomMax)}>
          <Icon name={layout.bottomMax ? 'chev' : 'up'} />
        </button>
        <button class="ibtn" title={titleWithKey('Masquer le panneau', 'view.toggleBottom')} onClick={() => setLayout('bottomOpen', false)}><Icon name="x" /></button>
      </div>
      <Show when={mounted().terminal && !layout.terminalInDock}>
        <div class="bview" classList={{ on: layout.bottomTab === 'terminal' }}><TerminalPanel /></div>
      </Show>
      <Show when={mounted().problems}><div class="bview" classList={{ on: layout.bottomTab === 'problems' }}><Problems /></div></Show>
      <Show when={mounted().log}><div class="bview" classList={{ on: layout.bottomTab === 'log' }}><LogView /></div></Show>
      <Show when={mounted().ai}><div class="bview" classList={{ on: layout.bottomTab === 'ai' }}><AiOutput /></div></Show>
    </section>
  );
}
