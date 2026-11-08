// SPDX-License-Identifier: GPL-3.0-or-later
// Menus flottants (déroulants et contextuels) : angles vifs, filet --line-strong, ombre unique.
import { For, Show, createSignal, onCleanup, onMount, type JSX } from 'solid-js';
import { Portal } from 'solid-js/web';
import { Icon } from './Icon';

export interface MenuItem {
  label?: string;
  /** Raccourci affiché */
  hint?: string | null;
  run?: () => void;
  disabled?: boolean | string;
  checked?: boolean;
  separator?: boolean;
  /** Lettre d'accès soulignée (Alt) */
  access?: string;
  submenu?: MenuItem[];
  danger?: boolean;
  icon?: string;
  /** Texte secondaire en --fg-3 */
  detail?: string;
  header?: boolean;
}

interface OpenMenu { items: MenuItem[]; x: number; y: number; minWidth?: number; onClose?: () => void; anchor?: HTMLElement; }
const [menu, setMenu] = createSignal<OpenMenu | null>(null);

export function openMenu(items: MenuItem[], at: { x: number; y: number } | HTMLElement, opts: { minWidth?: number; onClose?: () => void } = {}): void {
  let x: number;
  let y: number;
  let anchor: HTMLElement | undefined;
  if (at instanceof HTMLElement) {
    const r = at.getBoundingClientRect();
    x = r.left;
    y = r.bottom + 1;
    anchor = at;
  } else ({ x, y } = at);
  menu()?.onClose?.();
  setMenu({ items, x, y, anchor, ...opts });
}
export function closeMenu(): void {
  menu()?.onClose?.();
  setMenu(null);
}
export const menuOpen = () => !!menu();

function renderLabel(label: string, access?: string): JSX.Element {
  if (!access) return label;
  const i = label.toLowerCase().indexOf(access.toLowerCase());
  if (i < 0) return label;
  return (
    <>
      {label.slice(0, i)}
      <u>{label[i]}</u>
      {label.slice(i + 1)}
    </>
  );
}

function MenuList(props: { items: MenuItem[]; x: number; y: number; minWidth?: number; level: number; onDone: () => void }) {
  let el!: HTMLDivElement;
  const [active, setActive] = createSignal(-1);
  const [sub, setSub] = createSignal<{ i: number; x: number; y: number } | null>(null);
  const [pos, setPos] = createSignal({ x: props.x, y: props.y });
  onMount(() => {
    const r = el.getBoundingClientRect();
    let { x, y } = pos();
    if (x + r.width > window.innerWidth - 4) x = Math.max(4, window.innerWidth - r.width - 4);
    if (y + r.height > window.innerHeight - 4) y = Math.max(4, window.innerHeight - r.height - 4);
    setPos({ x, y });
    if (props.level === 0) el.focus();
  });
  const enabled = (i: number) => {
    const it = props.items[i];
    return it && !it.separator && !it.header && !it.disabled;
  };
  const move = (d: 1 | -1) => {
    let i = active();
    for (let k = 0; k < props.items.length; k++) {
      i = (i + d + props.items.length) % props.items.length;
      if (enabled(i)) return setActive(i);
    }
  };
  const activate = (i: number, row?: HTMLElement) => {
    const it = props.items[i];
    if (!it || it.disabled || it.separator) return;
    if (it.submenu) {
      const r = (row ?? el.children[i] as HTMLElement).getBoundingClientRect();
      setSub({ i, x: r.right - 2, y: r.top - 4 });
      return;
    }
    props.onDone();
    queueMicrotask(() => it.run?.());
  };
  const onKey = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === 'ArrowDown') { e.preventDefault(); move(1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); move(-1); }
    else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); if (active() >= 0) activate(active()); }
    else if (e.key === 'Escape') { e.preventDefault(); props.onDone(); }
    else if (e.key === 'ArrowRight' && props.items[active()]?.submenu) { e.preventDefault(); activate(active()); }
    else if (e.key.length === 1) {
      const i = props.items.findIndex((it) => it.access && it.access.toLowerCase() === e.key.toLowerCase() && !it.disabled);
      if (i >= 0) { e.preventDefault(); activate(i); }
    }
  };
  return (
    <>
      <div
        ref={el}
        class="menu"
        role="menu"
        tabIndex={-1}
        style={{ left: `${pos().x}px`, top: `${pos().y}px`, 'min-width': `${props.minWidth ?? 220}px` }}
        onKeyDown={onKey}
        onMouseDown={(e) => e.stopPropagation()}
      >
        <For each={props.items}>
          {(it, i) =>
            it.separator ? (
              <div class="menu-sep" role="separator" />
            ) : it.header ? (
              <div class="menu-head">{it.label}</div>
            ) : (
              <button
                class="menu-item"
                classList={{ on: active() === i(), dis: !!it.disabled, danger: !!it.danger }}
                role="menuitem"
                aria-disabled={it.disabled ? 'true' : undefined}
                title={typeof it.disabled === 'string' ? it.disabled : undefined}
                onMouseEnter={(e) => {
                  setActive(i());
                  if (it.submenu) activate(i(), e.currentTarget);
                  else setSub(null);
                }}
                onClick={(e) => activate(i(), e.currentTarget)}
              >
                <span class="mi-check">{it.checked ? <Icon name="check" size={12} /> : null}</span>
                <span class="mi-label">
                  {renderLabel(it.label ?? '', it.access)}
                  <Show when={it.detail}><span class="mi-detail">{it.detail}</span></Show>
                </span>
                <Show when={it.hint}><span class="mi-hint">{it.hint}</span></Show>
                <Show when={it.submenu}><Icon name="chevr" size={12} /></Show>
              </button>
            )
          }
        </For>
      </div>
      <Show when={sub()}>
        {(s) => <MenuList items={props.items[s().i].submenu!} x={s().x} y={s().y} level={props.level + 1} onDone={props.onDone} />}
      </Show>
    </>
  );
}

export function MenuHost() {
  const onDown = () => closeMenu();
  onMount(() => {
    window.addEventListener('mousedown', onDown);
    window.addEventListener('blur', onDown);
    window.addEventListener('resize', onDown);
  });
  onCleanup(() => {
    window.removeEventListener('mousedown', onDown);
    window.removeEventListener('blur', onDown);
    window.removeEventListener('resize', onDown);
  });
  return (
    <Show when={menu()}>
      {(m) => (
        <Portal>
          <div class="menu-layer" data-scope="list">
            <MenuList items={m().items} x={m().x} y={m().y} minWidth={m().minWidth} level={0} onDone={closeMenu} />
          </div>
        </Portal>
      )}
    </Show>
  );
}
