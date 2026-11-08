// SPDX-License-Identifier: GPL-3.0-or-later
// Journal (LOG-09) : log brut virtualisé en lecture seule, lignes importantes surlignées, sortie en direct
// pendant la compilation, recherche (Ctrl+F dans le panneau).
import { Show, createEffect, createMemo, createSignal, on } from 'solid-js';
import { VirtualList } from '../components/VirtualList';
import { Icon } from '../components/Icon';
import * as ipc from '../ipc/commands';
import { compile as cstate, isCompiling } from '../state/compile';
import { problems } from '../state/diagnostics';

function lineClass(l: string): string {
  if (/^!|^\.\/.*:\d+:|Error|Fatal|Emergency stop/.test(l)) return 'e';
  if (/Warning|undefined/i.test(l)) return 'w';
  if (/^(Overfull|Underfull)/.test(l)) return 'i';
  if (/Output written|All targets .* up-to-date|SyncTeX written/.test(l)) return 'ok';
  return '';
}

export function LogView() {
  const [text, setText] = createSignal('');
  const [truncated, setTruncated] = createSignal(false);
  const [q, setQ] = createSignal('');
  const [findOpen, setFindOpen] = createSignal(false);
  const [hit, setHit] = createSignal(0);
  let follow = true;
  createEffect(on(() => cstate.last?.jobId, async (id) => {
    if (!id && !cstate.running) return;
    try {
      const r = await ipc.compileLogRead({ jobId: id ?? null });
      setText(r.text);
      setTruncated(r.truncated);
    } catch {
      /* pas encore de journal */
    }
  }));
  const lines = createMemo(() => (isCompiling() && cstate.liveLog ? cstate.liveLog : text()).split('\n'));
  const hits = createMemo(() => {
    const s = q().toLowerCase();
    if (!s) return [] as number[];
    const out: number[] = [];
    lines().forEach((l, i) => l.toLowerCase().includes(s) && out.push(i));
    return out;
  });
  // Ligne du journal du problème sélectionné
  const target = createMemo(() => {
    const d = problems.list.find((x) => x.id === problems.selectedId);
    return d ? d.logLine - 1 : null;
  });
  let scrollEl: HTMLDivElement | undefined;
  createEffect(on(() => lines().length, () => {
    if (follow && isCompiling() && scrollEl) requestAnimationFrame(() => scrollEl && (scrollEl.scrollTop = scrollEl.scrollHeight));
  }));
  return (
    <div class="logview" onKeyDown={(e) => { if (e.ctrlKey && e.code === 'KeyF') { e.preventDefault(); e.stopPropagation(); setFindOpen(true); } }}>
      <Show when={findOpen()}>
        <div class="log-find">
          <input class="field-in" placeholder="Rechercher dans le journal" autofocus value={q()} onInput={(e) => { setQ(e.currentTarget.value); setHit(0); }}
            onKeyDown={(e) => { if (e.key === 'Enter') setHit((h) => (hits().length ? (h + (e.shiftKey ? -1 : 1) + hits().length) % hits().length : 0)); if (e.key === 'Escape') setFindOpen(false); }} />
          <span class="find-count num">{hits().length ? `${hit() + 1} / ${hits().length}` : q() ? 'Aucun résultat' : ''}</span>
          <button class="ibtn" onClick={() => setFindOpen(false)}><Icon name="x" size={14} /></button>
        </div>
      </Show>
      <Show when={truncated()}><p class="panel-note">Journal tronqué : seule la fin du fichier (8 Mio) est affichée.</p></Show>
      <Show when={lines().length > 1 || lines()[0]} fallback={<p class="panel-empty">Pas encore de journal. Compilez avec F5.</p>}>
        <VirtualList
          items={lines()}
          rowHeight={17}
          class="log"
          tabIndex={0}
          ariaLabel="Journal de compilation"
          ref={(el) => { scrollEl = el; el.addEventListener('scroll', () => { follow = el.scrollTop + el.clientHeight >= el.scrollHeight - 30; }); }}
          scrollToIndex={hits().length ? hits()[hit()] : target()}
        >
          {(l, i) => <div class={`log-line ${lineClass(l)}`} classList={{ hit: hits()[hit()] === i(), target: target() === i() }}>{l || ' '}</div>}
        </VirtualList>
      </Show>
    </div>
  );
}
