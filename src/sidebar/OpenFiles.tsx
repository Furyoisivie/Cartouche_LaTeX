// SPDX-License-Identifier: GPL-3.0-or-later
// Section repliable "Fichiers ouverts" (UX 3.4), disponible sous toutes les vues.
import { For, Show } from 'solid-js';
import { editors, closeTab, setActive, isSpecialTab } from '../state/editors';
import { layout, setLayout } from '../state/layout';
import { basename } from '../util/text';

export function OpenFiles() {
  const tabs = () => editors.groups.flatMap((g, gi) => g.tabs.filter((t) => !isSpecialTab(t)).map((t) => ({ t, gi })));
  return (
    <div class="side-foot">
      <button class="phead" onClick={() => setLayout('openFilesOpen', !layout.openFilesOpen)} aria-expanded={layout.openFilesOpen}>
        <span class="tw"><svg viewBox="0 0 10 10" width="10" height="10">{layout.openFilesOpen ? <path d="M2 3l3 4 3-4" /> : <path d="M3 2l4 3-4 3" />}</svg></span>
        Fichiers ouverts<span class="grow" /><span class="cntx">{tabs().length}</span>
      </button>
      <Show when={layout.openFilesOpen}>
        <div class="openfiles">
          <For each={tabs()}>
            {(x) => (
              <div class="row" classList={{ cur: editors.groups[x.gi].active === x.t && editors.activeGroup === x.gi }} style={{ 'padding-left': '22px' }} onClick={() => setActive(x.gi, x.t)} title={x.t}>
                <span class="t">{basename(x.t)}</span>
                <Show when={editors.meta[x.t]?.dirty}><span class="dot" /></Show>
                <button class="x mini" aria-label={`Fermer ${basename(x.t)}`} onClick={(e) => { e.stopPropagation(); void closeTab(x.gi, x.t); }}><svg viewBox="0 0 10 10"><path d="M1 1l8 8M9 1L1 9" /></svg></button>
              </div>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
