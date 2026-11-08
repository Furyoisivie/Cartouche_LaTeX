// SPDX-License-Identifier: GPL-3.0-or-later
// Recherche dans le projet (UX 3.4, SRC-01 à SRC-03) : options, résultats groupés par fichier, remplacement
// sélectif ; les fichiers ouverts sont remplacés dans leurs tampons (annulables), les autres sur le disque.
import { For, Show, createSignal, onCleanup, onMount } from 'solid-js';
import { createStore, produce } from 'solid-js/store';
import { Icon } from '../components/Icon';
import * as ipc from '../ipc/commands';
import { onSearchDone, onSearchResults } from '../ipc/events';
import type { IpcError, SearchMatch, SearchReq } from '../ipc/types';
import { editors, openFile, openRels, viewFor } from '../state/editors';
import { notify, statusMessage } from '../state/notifications';
import { debounce } from '../util/debounce';
import { confirmDialog } from '../components/Dialog';

interface Res { rel: string; matches: SearchMatch[]; open: boolean; excluded: Record<number, boolean>; }

export function SearchView() {
  const [q, setQ] = createSignal('');
  const [repl, setRepl] = createSignal('');
  const [opts, setOpts] = createStore({ isRegex: false, caseSensitive: false, wholeWord: false, scope: 'project' as 'project' | 'openFiles', replace: false });
  const [res, setRes] = createStore<{ list: Res[]; done: null | { total: number; files: number; ms: number; truncated: boolean }; error: string | null }>({ list: [], done: null, error: null });
  let job: string | null = null;

  onMount(async () => {
    const u1 = await onSearchResults((r) => {
      if (r.jobId !== job) return;
      setRes('list', produce((l) => { l.push({ rel: r.rel, matches: r.matches, open: true, excluded: {} }); }));
    });
    const u2 = await onSearchDone((d) => {
      if (d.jobId !== job) return;
      setRes({ done: { total: d.totalMatches, files: d.totalFiles, ms: d.durationMs, truncated: d.truncated }, error: d.error?.message ?? null });
    });
    onCleanup(() => { u1(); u2(); });
  });

  const req = (): SearchReq => ({
    query: q(), isRegex: opts.isRegex, caseSensitive: opts.caseSensitive, wholeWord: opts.wholeWord, scope: opts.scope,
    openRels: openRels(), includeGlobs: [], excludeGlobs: [], maxResults: 20000,
  });
  const run = debounce(async () => {
    if (job) void ipc.searchCancel({ jobId: job }).catch(() => undefined);
    setRes({ list: [], done: null, error: null });
    if (!q()) return;
    try {
      job = (await ipc.searchStart(req())).jobId;
    } catch (e) {
      setRes('error', (e as IpcError).message);
    }
  }, 200);

  const replaceAll = async () => {
    const rels = res.list.map((r) => r.rel);
    if (!rels.length) return;
    const n = res.list.reduce((k, r) => k + r.matches.length - Object.values(r.excluded).filter(Boolean).length, 0);
    if (!(await confirmDialog('Remplacer', `Remplacer ${n} occurrence${n > 1 ? 's' : ''} dans ${rels.length} fichier${rels.length > 1 ? 's' : ''} ?`, 'Remplacer'))) return;
    const re = buildRe();
    const disk: string[] = [];
    let inBuffers = 0;
    for (const r of res.list) {
      const v = viewFor(r.rel);
      if (v && editors.meta[r.rel]) {
        // Tampons ouverts : une transaction annulable par fichier
        const changes = r.matches.filter((_m, i) => !r.excluded[i]).map((m) => {
          const line = v.state.doc.line(m.line);
          const from = line.from + m.column;
          const text = v.state.sliceDoc(from, from + m.length);
          return { from, to: from + m.length, insert: opts.isRegex ? text.replace(re, repl()) : repl() };
        });
        v.dispatch({ changes, userEvent: 'input.replace' });
        inBuffers += changes.length;
      } else if (!Object.values(r.excluded).some(Boolean)) disk.push(r.rel);
    }
    let done = inBuffers;
    if (disk.length) {
      try {
        const out = await ipc.searchReplace({ search: req(), replacement: repl(), rels: disk });
        done += out.replacements;
        for (const f of out.failed) notify('error', `${f.rel} : ${f.error.message}`);
      } catch (e) {
        notify('error', (e as IpcError).message);
      }
    }
    statusMessage(`${done} remplacement${done > 1 ? 's' : ''} effectué${done > 1 ? 's' : ''}.`);
    run();
  };
  const buildRe = () => {
    const src = opts.isRegex ? q() : q().replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    return new RegExp(opts.wholeWord ? `\\b${src}\\b` : src, opts.caseSensitive ? '' : 'i');
  };

  const optBtn = (k: 'caseSensitive' | 'wholeWord' | 'isRegex', label: string, title: string) => (
    <button class="opt" classList={{ on: opts[k] }} aria-pressed={opts[k]} title={title} onClick={() => { setOpts(k, !opts[k]); run(); }}>{label}</button>
  );

  return (
    <>
      <div class="phead">Rechercher<span class="grow" />
        <button class="ibtn" classList={{ on: opts.replace }} title="Remplacer" onClick={() => setOpts('replace', !opts.replace)}><Icon name="refresh" size={14} /></button>
      </div>
      <div class="search-form">
        <div class="search-row">
          <input id="project-search" class="field-in" placeholder="Rechercher" value={q()} onInput={(e) => { setQ(e.currentTarget.value); run(); }} onKeyDown={(e) => e.key === 'Enter' && run.flush()} />
          {optBtn('caseSensitive', 'Aa', 'Respecter la casse')}
          {optBtn('wholeWord', 'Mot', 'Mot entier')}
          {optBtn('isRegex', '.*', 'Expression régulière')}
        </div>
        <Show when={opts.replace}>
          <div class="search-row">
            <input class="field-in" placeholder="Remplacer par ($1, ${nom})" value={repl()} onInput={(e) => setRepl(e.currentTarget.value)} />
            <button class="btn" disabled={!res.list.length} onClick={() => void replaceAll()}>Tout</button>
          </div>
        </Show>
        <div class="search-scope">
          <label><input type="radio" checked={opts.scope === 'project'} onChange={() => { setOpts('scope', 'project'); run(); }} /> Projet</label>
          <label><input type="radio" checked={opts.scope === 'openFiles'} onChange={() => { setOpts('scope', 'openFiles'); run(); }} /> Fichiers ouverts</label>
        </div>
      </div>
      <div class="search-results tree">
        <Show when={res.error}><p class="search-msg err">{res.error}</p></Show>
        <Show when={res.done}>
          <p class="search-msg">{res.done!.total} résultat{res.done!.total > 1 ? 's' : ''} dans {res.done!.files} fichier{res.done!.files > 1 ? 's' : ''}{res.done!.truncated ? ' (tronqué)' : ''}</p>
        </Show>
        <For each={res.list}>
          {(r, ri) => (
            <>
              <div class="pgroup" onClick={() => setRes('list', ri(), 'open', !r.open)}>
                <span class="tw"><svg viewBox="0 0 10 10">{r.open ? <path d="M2 3l3 4 3-4" /> : <path d="M3 2l4 3-4 3" />}</svg></span>
                <span class="t">{r.rel.split('/').pop()}</span><span class="path">{r.rel.includes('/') ? r.rel.slice(0, r.rel.lastIndexOf('/')) : ''}</span>
                <span class="cnt">{r.matches.length}</span>
              </div>
              <Show when={r.open}>
                <For each={r.matches}>
                  {(m, mi) => (
                    <div class="srch-row" classList={{ excl: !!r.excluded[mi()] }} onClick={() => void openFile(r.rel, { line: m.line, column: m.column, length: m.length })}>
                      <Show when={opts.replace}>
                        <input type="checkbox" checked={!r.excluded[mi()]} onClick={(e) => e.stopPropagation()} onChange={(e) => setRes('list', ri(), 'excluded', mi(), !e.currentTarget.checked)} />
                      </Show>
                      <span class="pv">
                        {m.preview.slice(0, m.previewColumn)}
                        <mark>{m.preview.slice(m.previewColumn, m.previewColumn + m.length)}</mark>
                        {m.preview.slice(m.previewColumn + m.length)}
                      </span>
                      <span class="ln-ref">{m.line}</span>
                    </div>
                  )}
                </For>
              </Show>
            </>
          )}
        </For>
      </div>
    </>
  );
}
