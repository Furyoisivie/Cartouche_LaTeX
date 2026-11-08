// SPDX-License-Identifier: GPL-3.0-or-later
// Structure du document (UX 3.4, PRJ-05) : arbre multi-fichiers virtualisé, labels, figures, TODO, préambule
// replié, séparateur "Annexes", section courante surlignée et suivie, clic = ligne, Ctrl+clic = SyncTeX avant.
import { Show, createMemo, createSignal, createEffect } from 'solid-js';
import { createStore } from 'solid-js/store';
import { VirtualList } from '../components/VirtualList';
import { Icon } from '../components/Icon';
import type { OutlineNode } from '../ipc/types';
import { project } from '../state/project';
import { activeRel, cursor, openFile } from '../state/editors';
import { syncForward } from '../commands/compile';

interface Row { node: OutlineNode | null; depth: number; number: string; sep?: string; hasChildren: boolean; }
const SECTION_KINDS = new Set(['part', 'chapter', 'section', 'subsection', 'subsubsection', 'paragraph']);

const [collapsed, setCollapsed] = createStore<Record<string, boolean>>({});

/** Numérotation des sections (1, 2.1, A...) d'après la classe : chapitres en tête si présents. */
function numberRows(nodes: readonly OutlineNode[], filter: string): Row[] {
  const rows: Row[] = [];
  const counters = [0, 0, 0, 0, 0, 0];
  let appendix = false;
  const hasChapters = (function find(ns: readonly OutlineNode[]): boolean {
    return ns.some((n) => n.kind === 'chapter' || find(n.children));
  })(nodes);
  const top = hasChapters ? 1 : 2;
  const f = filter.trim().toLowerCase();
  const matches = (n: OutlineNode): boolean => !f || n.title.toLowerCase().includes(f) || n.children.some(matches);
  const visit = (ns: readonly OutlineNode[], depth: number) => {
    for (const n of ns) {
      if (n.kind === 'appendix') {
        appendix = true;
        counters.fill(0);
        rows.push({ node: null, depth: 0, number: '', sep: 'Annexes', hasChildren: false });
        continue;
      }
      if (!matches(n)) continue;
      let number = '';
      if (SECTION_KINDS.has(n.kind) && !n.starred) {
        const lvl = { part: 0, chapter: 1, section: 2, subsection: 3, subsubsection: 4, paragraph: 5 }[n.kind as 'part'] ?? 2;
        if (lvl >= top) {
          counters[lvl]++;
          for (let i = lvl + 1; i < counters.length; i++) counters[i] = 0;
          const parts = counters.slice(top, lvl + 1).map((c, i) => (i === 0 && appendix ? String.fromCharCode(64 + c) : String(c)));
          number = lvl <= top + 2 ? parts.join('.') : '';
        }
      }
      const hasChildren = n.children.length > 0;
      rows.push({ node: n, depth, number, hasChildren });
      const isCollapsed = collapsed[n.id] ?? n.kind === 'preamble';
      if (hasChildren && (!isCollapsed || f)) visit(n.children, depth + 1);
    }
  };
  visit(nodes, 0);
  return rows;
}

function kindIcon(n: OutlineNode) {
  switch (n.kind) {
    case 'label': return /^eq:/.test(n.title) ? <Icon name="eq" size={12} /> : /^tab:/.test(n.title) ? <Icon name="table" size={12} /> : <Icon name="tag" size={12} />;
    case 'figure': return <Icon name="image" size={12} />;
    case 'table': return <Icon name="table" size={12} />;
    case 'todo': return <span class="g g-warn" />;
    case 'package': case 'documentclass': return <Icon name="file" size={12} />;
    case 'localSty': return <Icon name="file" size={12} style={{ color: 'var(--accent)' }} />;
    case 'include': return <Icon name="file" size={12} />;
    default: return null;
  }
}

export function OutlineView() {
  const [filter, setFilter] = createSignal('');
  const rows = createMemo(() => numberRows(project.outline?.nodes ?? [], filter()));
  // Section courante : dernier nœud de section du fichier actif avant le curseur
  const currentId = createMemo(() => {
    const rel = activeRel();
    const line = cursor().line;
    let best: OutlineNode | null = null;
    for (const r of rows()) {
      const n = r.node;
      if (n && n.rel === rel && SECTION_KINDS.has(n.kind) && n.line <= line && (!best || n.line >= best.line)) best = n;
    }
    return best?.id ?? null;
  });
  const curIndex = createMemo(() => rows().findIndex((r) => r.node?.id === currentId()));
  const [sel, setSel] = createSignal<number>(-1);
  createEffect(() => setSel(curIndex()));
  const activate = (r: Row, e?: MouseEvent | KeyboardEvent) => {
    if (!r.node) return;
    if (e?.ctrlKey) {
      void syncForward({ rel: r.node.rel, line: r.node.line });
      return;
    }
    void openFile(r.node.rel, { line: r.node.line, center: true });
  };
  const toggle = (n: OutlineNode) => setCollapsed(n.id, !(collapsed[n.id] ?? n.kind === 'preamble'));
  const collapseAll = () => {
    const walk = (ns: readonly OutlineNode[]) => ns.forEach((n) => { if (n.children.length) setCollapsed(n.id, true); walk(n.children); });
    walk(project.outline?.nodes ?? []);
  };
  const onKey = (e: KeyboardEvent) => {
    const list = rows();
    if (e.key === 'ArrowDown') { e.preventDefault(); setSel((i) => Math.min(list.length - 1, i + 1)); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); setSel((i) => Math.max(0, i - 1)); }
    else if (e.key === 'Enter') { e.preventDefault(); const r = list[sel()]; if (r) activate(r, e); }
    else if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
      const r = list[sel()];
      if (r?.node && r.hasChildren) { e.preventDefault(); setCollapsed(r.node.id, e.key === 'ArrowLeft'); }
    }
  };
  return (
    <>
      <div class="phead">Structure<span class="grow" />
        <button class="ibtn" title="Tout replier" onClick={collapseAll}><Icon name="up" size={14} /></button>
      </div>
      <label class="filter">
        <Icon name="search" size={13} />
        <input placeholder="Filtrer" value={filter()} onInput={(e) => setFilter(e.currentTarget.value)} aria-label="Filtrer la structure" />
      </label>
      <Show
        when={project.outline && project.outline.nodes.length}
        fallback={<div class="tree-skeleton" aria-hidden="true"><i /><i /><i style={{ width: '60%' }} /></div>}
      >
        <VirtualList items={rows()} rowHeight={22} class="tree" role="tree" ariaLabel="Structure du document" tabIndex={0} onKeyDown={onKey} scrollToIndex={sel()} scope="outline">
          {(r, i) =>
            r.sep ? (
              <div class="sep">{r.sep}</div>
            ) : (
              <div
                class="row"
                classList={{
                  cur: r.node!.id === currentId(),
                  sel: i() === sel(),
                  sub: r.depth > 0 && SECTION_KINDS.has(r.node!.kind),
                  leaf: ['label', 'package', 'documentclass', 'localSty'].includes(r.node!.kind),
                  todo: r.node!.kind === 'todo',
                  pre: r.node!.kind === 'preamble',
                }}
                role="treeitem"
                aria-level={r.depth + 1}
                aria-expanded={r.hasChildren ? !(collapsed[r.node!.id] ?? r.node!.kind === 'preamble') : undefined}
                aria-current={r.node!.id === currentId() ? 'true' : undefined}
                style={{ 'padding-left': `${8 + r.depth * 12 + (r.hasChildren || SECTION_KINDS.has(r.node!.kind) || r.node!.kind === 'preamble' ? 0 : 4)}px` }}
                title={`${r.node!.rel}:${r.node!.line}${SECTION_KINDS.has(r.node!.kind) ? ' (Ctrl+clic : aller dans le PDF)' : ''}`}
                onClick={(e) => { setSel(i()); activate(r, e); }}
              >
                <Show when={r.hasChildren || SECTION_KINDS.has(r.node!.kind) || r.node!.kind === 'preamble'} fallback={<span class="kind">{kindIcon(r.node!)}</span>}>
                  <span class="tw" onClick={(e) => { e.stopPropagation(); if (r.hasChildren) toggle(r.node!); }}>
                    <Show when={r.hasChildren}>
                      <svg viewBox="0 0 10 10">{(collapsed[r.node!.id] ?? r.node!.kind === 'preamble') ? <path d="M3 2l4 3-4 3" /> : <path d="M2 3l3 4 3-4" />}</svg>
                    </Show>
                  </span>
                </Show>
                <Show when={r.number}><span class="nb">{r.number}</span></Show>
                <span class="t">{r.node!.kind === 'preamble' ? 'Préambule' : r.node!.title}</span>
                <span class="ln-ref">{r.node!.kind === 'preamble' ? r.node!.rel.split('/').pop() : r.node!.line}</span>
              </div>
            )
          }
        </VirtualList>
      </Show>
    </>
  );
}
