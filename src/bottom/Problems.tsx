// SPDX-License-Identifier: GPL-3.0-or-later
// Panneau Problèmes (LOG-08) : groupé par fichier, trié par ligne, filtres avec compteurs, filtre texte,
// virtualisé ; Entrée ou double-clic va à la ligne ; E expliquer, C corriger, Ctrl+C copier.
import { Show, createMemo, createSignal } from 'solid-js';
import { VirtualList } from '../components/VirtualList';
import { Icon } from '../components/Icon';
import type { Diagnostic } from '../ipc/types';
import { groupKey, problems, setProblems, visibleProblems } from '../state/diagnostics';
import { editors } from '../state/editors';
import { gotoProblem } from '../commands/compile';
import { explain, fixWithAi } from '../commands/ai';
import { compile as cstate } from '../state/compile';
import { registerCommands } from '../palette/commandRegistry';

type Row = { kind: 'group'; key: string; count: number } | { kind: 'item'; d: Diagnostic };
const GLYPH = { error: 'g-err', warning: 'g-warn', badbox: 'g-info', info: 'g-info' } as const;

/** Message lisible : code entre balises <code> pour les commandes et labels. */
function Msg(props: { d: Diagnostic }) {
  const parts = () => {
    const m = props.d.message;
    const re = /(\\[a-zA-Z@]+|`[^']+'|‘[^’]+’)/g;
    const out: { t: string; code: boolean }[] = [];
    let i = 0;
    for (const x of m.matchAll(re)) {
      out.push({ t: m.slice(i, x.index), code: false });
      out.push({ t: x[0].replace(/^[`‘]|['’]$/g, ''), code: true });
      i = (x.index ?? 0) + x[0].length;
    }
    out.push({ t: m.slice(i), code: false });
    return out;
  };
  return <>{parts().map((p) => (p.code ? <code>{p.t}</code> : p.t))}</>;
}

// Commandes de portée liste (E, C)
const selectedDiag = () => problems.list.find((d) => d.id === problems.selectedId) ?? null;
registerCommands([
  { id: 'problems.explain', title: 'Problèmes : expliquer', category: 'Problèmes', hidden: true, run: () => { const d = selectedDiag(); if (!d) return false; void explain(d); } },
  { id: 'problems.fix', title: "Problèmes : corriger avec l'IA", category: 'Problèmes', hidden: true, run: () => { const d = selectedDiag(); if (!d) return false; void fixWithAi(d); } },
]);

export function Problems() {
  const [textFilter, setTextFilter] = createSignal('');
  const counts = () => {
    const c = { error: 0, warning: 0, badbox: 0 };
    for (const d of problems.list) c[d.severity === 'error' ? 'error' : d.severity === 'warning' ? 'warning' : 'badbox']++;
    return c;
  };
  const rows = createMemo<Row[]>(() => {
    void textFilter();
    const list = visibleProblems(problems, new Set(editors.ignored));
    const out: Row[] = [];
    let cur = '';
    const groups = new Map<string, number>();
    for (const d of list) groups.set(groupKey(d), (groups.get(groupKey(d)) ?? 0) + 1);
    for (const d of list) {
      const k = groupKey(d);
      if (k !== cur) {
        cur = k;
        out.push({ kind: 'group', key: k, count: groups.get(k)! });
      }
      if (!problems.collapsed[k]) out.push({ kind: 'item', d });
    }
    return out;
  });
  const selIndex = () => rows().findIndex((r) => r.kind === 'item' && r.d.id === problems.selectedId);
  const selected = selectedDiag;
  const go = (d: Diagnostic) => void gotoProblem(d, { focus: true });
  const step = (dir: 1 | -1) => {
    const items = rows().filter((r): r is Extract<Row, { kind: 'item' }> => r.kind === 'item');
    if (!items.length) return;
    const i = items.findIndex((r) => r.d.id === problems.selectedId);
    const n = items[Math.max(0, Math.min(items.length - 1, i < 0 ? 0 : i + dir))];
    setProblems('selectedId', n.d.id);
  };
  const onKey = (e: KeyboardEvent) => {
    const d = selected();
    if (e.key === 'ArrowDown') { e.preventDefault(); step(1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); step(-1); }
    else if (e.key === 'Enter' && d) { e.preventDefault(); go(d); }
    else if (e.key === 'c' && e.ctrlKey && d) { e.preventDefault(); void navigator.clipboard?.writeText(d.message); }
  };
  const filt = (k: 'error' | 'warning' | 'badbox', label: string, glyph: string) => (
    <button class="pfilt" classList={{ on: problems.filters[k] }} aria-pressed={problems.filters[k]} onClick={() => setProblems('filters', k, !problems.filters[k])}>
      <span class={`g ${glyph}`} />{label} {counts()[k]}
    </button>
  );
  return (
    <>
      <div class="ptoolbar">
        {filt('error', 'Erreurs', 'g-err')}
        {filt('warning', 'Avertissements', 'g-warn')}
        {filt('badbox', 'Bad boxes', 'g-info')}
        <span class="grow" />
        <label class="filter">
          <Icon name="search" size={13} />
          <input placeholder="Filtrer les problèmes" value={problems.text} onInput={(e) => { setProblems('text', e.currentTarget.value); setTextFilter(e.currentTarget.value); }} />
        </label>
      </div>
      <Show
        when={rows().length}
        fallback={<p class="panel-empty">{cstate.last ? 'Aucun problème dans la dernière compilation.' : 'Pas encore compilé.'}</p>}
      >
        <VirtualList items={rows()} rowHeight={24} class="plist" role="listbox" ariaLabel="Problèmes" tabIndex={0} onKeyDown={onKey} scope="list" scrollToIndex={selIndex() >= 0 ? selIndex() : null}>
          {(r) =>
            r.kind === 'group' ? (
              <div class="pgroup" onClick={() => setProblems('collapsed', r.key, !problems.collapsed[r.key])}>
                <span class="tw"><svg viewBox="0 0 10 10">{problems.collapsed[r.key] ? <path d="M3 2l4 3-4 3" /> : <path d="M2 3l3 4 3-4" />}</svg></span>
                {r.key}<span class="cnt">{r.count}</span>
              </div>
            ) : (
              <div
                class="prow"
                classList={{ sel: r.d.id === problems.selectedId }}
                role="option"
                aria-selected={r.d.id === problems.selectedId}
                onClick={() => setProblems('selectedId', r.d.id)}
                onDblClick={() => go(r.d)}
                title={r.d.raw}
              >
                <span class={`g ${GLYPH[r.d.severity]}`} />
                <span class="msg"><Msg d={r.d} /></span>
                <Show when={r.d.id === problems.selectedId}>
                  <span class="acts">
                    <button class="btn" onClick={(e) => { e.stopPropagation(); void explain(r.d); }}>Expliquer<kbd>E</kbd></button>
                    <button class="btn" onClick={(e) => { e.stopPropagation(); void fixWithAi(r.d); }}>Corriger avec l'IA<kbd>C</kbd></button>
                  </span>
                </Show>
                <span class="loc">{r.d.file?.rel ? `${r.d.file.rel.split('/').pop()}:${r.d.line ?? ''}` : `journal l.${r.d.logLine}`}</span>
              </div>
            )
          }
        </VirtualList>
      </Show>
    </>
  );
}
