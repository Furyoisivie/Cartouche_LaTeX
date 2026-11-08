// SPDX-License-Identifier: GPL-3.0-or-later
// Palette de commandes et ouverture rapide (UX 5, PAL-01 à PAL-03) : surface de 600 px, préfixes `>`
// commandes, (vide) fichiers, `@` symboles du fichier, `#` labels, `:` ligne, `?` aide ; tri flou puis
// fréquence ; 5 récentes ; commandes indisponibles grisées avec la raison ; Alt+Entrée sans fermer.
import { For, Show, createEffect, createMemo, createSignal, onCleanup, onMount } from 'solid-js';
import { Portal } from 'solid-js/web';
import { VirtualList } from '../components/VirtualList';
import { app, closePalette } from '../state/app';
import { allCommands, getCommand, recentCommands, runCommand, usageScore, type Command } from './commandRegistry';
import { fuzzyRank } from './fuzzy';
import { shortcutFor } from '../keyboard/dispatcher';
import { fileList } from '../state/files';
import { activeRel, activeView, editors, openFile, revealPos } from '../state/editors';
import { outlineLabels, project, walkOutline } from '../state/project';
import { openProject } from '../commands/file';
import { basename, dirname } from '../util/text';

interface Item {
  key: string;
  label: string;
  detail?: string;
  category?: string;
  hint?: string | null;
  disabled?: string | null;
  positions?: number[];
  run: (opts: { keepOpen: boolean; side: boolean; preview: boolean }) => void;
  header?: boolean;
}

function Highlight(props: { text: string; positions?: number[] }) {
  const set = () => new Set(props.positions ?? []);
  return <For each={[...props.text]}>{(ch, i) => (set().has(i()) ? <b>{ch}</b> : ch)}</For>;
}

export function Palette() {
  let input!: HTMLInputElement;
  const [value, setValue] = createSignal(app.palette.initial);
  const [sel, setSel] = createSignal(0);
  const prevFocus = document.activeElement as HTMLElement | null;
  onMount(() => {
    input.focus();
    const len = input.value.length;
    input.setSelectionRange(len, len);
  });
  onCleanup(() => {
    if (document.activeElement === document.body || !document.activeElement) prevFocus?.focus?.();
  });
  const mode = () => {
    const v = value();
    if (v.startsWith('>')) return 'commands';
    if (v.startsWith('@')) return 'symbols';
    if (v.startsWith('#')) return 'labels';
    if (v.startsWith(':')) return 'line';
    if (v.startsWith('?')) return 'help';
    if (v.startsWith('projet:')) return 'projects';
    return 'files';
  };
  const query = () => value().replace(/^(>|@|#|:|\?|projet:)\s*/, '');

  const commandItem = (c: Command, positions?: number[]): Item => ({
    key: c.id, label: c.title, category: c.category, hint: shortcutFor(c.id), disabled: c.disabled?.() ?? null, positions,
    run: ({ keepOpen }) => {
      if (!keepOpen) closePalette();
      queueMicrotask(() => runCommand(c.id, undefined, { track: true }));
    },
  });

  const items = createMemo<Item[]>(() => {
    const q = query();
    switch (mode()) {
      case 'commands': {
        const cmds = allCommands().filter((c) => !c.hidden && !c.id.startsWith('v1.'));
        if (!q) {
          const rec = recentCommands().map(getCommand).filter((c): c is Command => !!c);
          const rest = cmds.filter((c) => !rec.includes(c)).sort((a, b) => a.category.localeCompare(b.category) || a.title.localeCompare(b.title));
          return [
            ...(rec.length ? [{ key: 'h-rec', label: 'Récentes', header: true, run: () => {} } as Item, ...rec.map((c) => commandItem(c))] : []),
            ...(rec.length ? [{ key: 'h-all', label: 'Toutes les commandes', header: true, run: () => {} } as Item] : []),
            ...rest.map((c) => commandItem(c)),
          ];
        }
        return fuzzyRank(q, cmds, (c) => `${c.category} : ${c.title}${c.keywords ? ' ' + c.keywords : ''}`, (c) => usageScore(c.id) * 2 - (c.disabled?.() ? 5 : 0))
          .map((r) => commandItem(r.item, r.positions.map((p) => p - r.item.category.length - 3).filter((p) => p >= 0)));
      }
      case 'files': {
        const files = fileList();
        const recentOpen = new Set([...editors.closed, ...Object.keys(editors.meta)]);
        const mk = (rel: string, positions?: number[]): Item => ({
          key: rel, label: basename(rel), detail: dirname(rel), positions,
          run: ({ keepOpen, side, preview }) => {
            if (!keepOpen) closePalette();
            if (side) {
              import('../state/editors').then((m) => { if (m.editors.groups.length < 2) m.split('vertical'); queueMicrotask(() => void openFile(rel, { group: 1, preview })); });
            } else void openFile(rel, { preview });
          },
        });
        if (!q) {
          const rec = [...recentOpen].filter((r) => files.some((f) => f.rel === r));
          return [...rec, ...files.map((f) => f.rel).filter((r) => !recentOpen.has(r))].slice(0, 300).map((r) => mk(r));
        }
        return fuzzyRank(q, files, (f) => f.rel, (f) => (recentOpen.has(f.rel) ? 3 : 0) + (f.role === 'tex' ? 1 : 0), 300).map((r) => {
          const nameStart = r.item.rel.lastIndexOf('/') + 1;
          return mk(r.item.rel, r.positions.map((p) => p - nameStart).filter((p) => p >= 0));
        });
      }
      case 'projects':
        return project.recent.filter((r) => !q || r.name.toLowerCase().includes(q.toLowerCase())).map((r) => ({
          key: r.path, label: r.name, detail: r.path, disabled: r.exists ? null : 'Dossier introuvable',
          run: () => { closePalette(); void openProject(r.path, { askIfOpen: true }); },
        }));
      case 'symbols': {
        const rel = activeRel();
        const nodes: { title: string; line: number; kind: string; rel: string }[] = [];
        if (project.outline) walkOutline(project.outline.nodes, (n) => {
          if (n.rel === rel && n.kind !== 'preamble' && n.kind !== 'package' && n.kind !== 'documentclass') nodes.push(n);
        });
        const ranked = q ? fuzzyRank(q, nodes, (n) => n.title).map((r) => ({ n: r.item, p: r.positions })) : nodes.map((n) => ({ n, p: [] as number[] }));
        return ranked.map(({ n, p }) => ({
          key: `${n.rel}:${n.line}:${n.title}`, label: n.title, detail: `l.${n.line}`, category: KIND[n.kind] ?? n.kind, positions: p,
          run: ({ keepOpen }) => { if (!keepOpen) closePalette(); void openFile(n.rel, { line: n.line }); },
        }));
      }
      case 'labels': {
        const labels = outlineLabels();
        const ranked = q ? fuzzyRank(q, labels, (l) => l.label).map((r) => ({ l: r.item, p: r.positions })) : labels.map((l) => ({ l, p: [] as number[] }));
        return ranked.map(({ l, p }) => ({
          key: `${l.rel}:${l.line}:${l.label}`, label: l.label, detail: `${l.rel}:${l.line}`, positions: p,
          run: ({ keepOpen }) => { if (!keepOpen) closePalette(); void openFile(l.rel, { line: l.line }); },
        }));
      }
      case 'line': {
        const v = activeView();
        const n = Number(q.split(/[:,]/)[0]);
        const col = Number(q.split(/[:,]/)[1] ?? '1');
        const total = v?.state.doc.lines ?? 0;
        if (!v) return [{ key: 'noeditor', label: 'Aucun éditeur actif', disabled: 'Ouvrez un fichier', run: () => {} }];
        return [{
          key: 'goto', label: n ? `Aller à la ligne ${n}${q.includes(':') ? `, colonne ${col}` : ''}` : `Tapez un numéro de ligne entre 1 et ${total}`,
          disabled: n >= 1 && n <= total ? null : 'Numéro hors limites',
          run: () => { closePalette(); revealPos(v, n, Math.max(0, col - 1)); v.focus(); },
        }];
      }
      case 'help':
        return [
          ['>', 'Commandes'], ['', 'Fichiers du projet (ouverture rapide)'], ['@', 'Symboles du fichier courant (sections, labels)'],
          ['#', 'Labels du projet'], [':', 'Aller à la ligne (:48)'], ['projet:', 'Projets récents'],
        ].map(([p, l]) => ({ key: 'help' + p, label: `${p || '(vide)'}  ${l}`, run: ({ keepOpen }) => { setValue(p); void keepOpen; input.focus(); } }));
    }
    return [];
  });

  createEffect(() => {
    void value();
    const first = items().findIndex((i) => !i.header);
    setSel(first < 0 ? 0 : first);
  });
  const move = (d: number) => {
    const list = items();
    let i = sel();
    for (let k = 0; k < list.length; k++) {
      i = Math.max(0, Math.min(list.length - 1, i + d));
      if (!list[i].header) break;
      if (i === 0 || i === list.length - 1) break;
    }
    setSel(i);
  };
  const exec = (e: KeyboardEvent | MouseEvent, idx = sel()) => {
    const it = items()[idx];
    if (!it || it.header || it.disabled) return;
    it.run({ keepOpen: e.altKey, side: e.ctrlKey, preview: e.shiftKey });
  };
  const onKey = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); closePalette(); prevFocus?.focus?.(); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); move(1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); move(-1); }
    else if (e.key === 'PageDown') { e.preventDefault(); move(10); }
    else if (e.key === 'PageUp') { e.preventDefault(); move(-10); }
    else if (e.key === 'Enter') { e.preventDefault(); exec(e); }
  };
  const placeholder = () => ({
    commands: 'Rechercher une commande', files: 'Rechercher un fichier (> commandes, @ symboles, # labels, : ligne, ? aide)',
    symbols: 'Aller à un symbole du fichier courant', labels: 'Aller à un label du projet', line: 'Aller à la ligne', help: 'Préfixes', projects: 'Projets récents',
  } as Record<string, string>)[mode()];
  return (
    <Portal>
      <div class="palette-layer" onMouseDown={() => closePalette()}>
        <div class="palette" role="dialog" aria-label="Palette de commandes" onMouseDown={(e) => e.stopPropagation()} data-scope="list">
          <input ref={input} class="palette-in" value={value()} placeholder={placeholder()} onInput={(e) => setValue(e.currentTarget.value)} onKeyDown={onKey}
            aria-controls="palette-list" aria-activedescendant={`pal-${sel()}`} spellcheck={false} />
          <Show when={items().length} fallback={<div class="palette-empty">Aucun résultat.</div>}>
            <VirtualList items={items()} rowHeight={26} class="palette-list" role="listbox" scrollToIndex={sel()} overscan={4}>
              {(it, i) =>
                it.header ? (
                  <div class="pal-head">{it.label}</div>
                ) : (
                  <div id={`pal-${i()}`} class="pal-row" classList={{ on: i() === sel(), dis: !!it.disabled }} role="option" aria-selected={i() === sel()} aria-disabled={!!it.disabled}
                    onMouseMove={() => setSel(i())} onClick={(e) => exec(e, i())} title={it.disabled ?? undefined}>
                    <Show when={it.category}><span class="pal-cat">{it.category} :</span></Show>
                    <span class="pal-label"><Highlight text={it.label} positions={it.positions} /></span>
                    <Show when={it.detail}><span class="pal-detail">{it.detail}</span></Show>
                    <Show when={it.disabled}><span class="pal-reason">{it.disabled}</span></Show>
                    <span class="grow" />
                    <Show when={it.hint}><kbd>{it.hint}</kbd></Show>
                  </div>
                )
              }
            </VirtualList>
          </Show>
        </div>
      </div>
    </Portal>
  );
}

const KIND: Record<string, string> = {
  part: 'Partie', chapter: 'Chapitre', section: 'Section', subsection: 'Sous-section', subsubsection: 'Sous-sous-section',
  paragraph: 'Paragraphe', label: 'Label', figure: 'Figure', table: 'Tableau', todo: 'TODO', include: 'Inclusion', localSty: 'Paquet local',
};
