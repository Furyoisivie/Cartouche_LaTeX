// SPDX-License-Identifier: GPL-3.0-or-later
// Liste virtualisée à hauteur de ligne fixe (UX 10.4) : arbre, Structure, Problèmes, palette, résultats.
import { For, createMemo, createSignal, onCleanup, onMount, type JSX } from 'solid-js';

export function VirtualList<T>(props: {
  items: readonly T[];
  rowHeight: number;
  overscan?: number;
  class?: string;
  role?: JSX.HTMLAttributes<HTMLDivElement>["role"];
  ariaLabel?: string;
  children: (item: T, index: () => number) => JSX.Element;
  ref?: (el: HTMLDivElement) => void;
  onKeyDown?: (e: KeyboardEvent) => void;
  tabIndex?: number;
  scope?: string;
  /** Index à garder visible (sélection clavier) */
  scrollToIndex?: number | null;
}) {
  let el!: HTMLDivElement;
  const [scrollTop, setScrollTop] = createSignal(0);
  const [height, setHeight] = createSignal(400);
  const over = () => props.overscan ?? 6;
  const range = createMemo(() => {
    const start = Math.max(0, Math.floor(scrollTop() / props.rowHeight) - over());
    const end = Math.min(props.items.length, Math.ceil((scrollTop() + height()) / props.rowHeight) + over());
    return { start, end };
  });
  const slice = createMemo(() => {
    const { start, end } = range();
    const out: { item: T; i: number }[] = [];
    for (let i = start; i < end; i++) out.push({ item: props.items[i], i });
    return out;
  });
  onMount(() => {
    const ro = new ResizeObserver(() => setHeight(el.clientHeight));
    ro.observe(el);
    setHeight(el.clientHeight);
    onCleanup(() => ro.disconnect());
  });
  createMemo(() => {
    const idx = props.scrollToIndex;
    if (idx === null || idx === undefined || !el) return;
    const top = idx * props.rowHeight;
    if (top < el.scrollTop) el.scrollTop = top;
    else if (top + props.rowHeight > el.scrollTop + el.clientHeight) el.scrollTop = top + props.rowHeight - el.clientHeight;
  });
  return (
    <div
      ref={(e) => {
        el = e;
        props.ref?.(e);
      }}
      class={`vlist ${props.class ?? ''}`}
      role={props.role}
      aria-label={props.ariaLabel}
      tabIndex={props.tabIndex}
      data-scope={props.scope}
      onScroll={() => setScrollTop(el.scrollTop)}
      onKeyDown={props.onKeyDown}
    >
      <div style={{ height: `${props.items.length * props.rowHeight}px`, position: 'relative' }}>
        <For each={slice()}>
          {(r) => (
            <div style={{ position: 'absolute', top: `${r.i * props.rowHeight}px`, left: 0, right: 0, height: `${props.rowHeight}px` }}>
              {props.children(r.item, () => r.i)}
            </div>
          )}
        </For>
      </div>
    </div>
  );
}
