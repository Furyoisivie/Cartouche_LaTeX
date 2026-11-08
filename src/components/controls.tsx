// SPDX-License-Identifier: GPL-3.0-or-later
// Contrôles de base : Toggle (interrupteur carré), Checkbox, Select (déroulant natif stylé), EmptyState, Spinner.
import { For, Show, type JSX } from 'solid-js';
import { openMenu, type MenuItem } from './Menu';
import { Icon } from './Icon';

export function Toggle(props: { on: boolean; onChange: (v: boolean) => void; label?: string; title?: string; disabled?: boolean }) {
  return (
    <button
      class="toggle"
      classList={{ off: !props.on }}
      role="switch"
      aria-checked={props.on}
      title={props.title}
      disabled={props.disabled}
      onClick={() => props.onChange(!props.on)}
    >
      <span class="sw" />
      {props.label}
    </button>
  );
}

export function Checkbox(props: { checked: boolean; onChange: (v: boolean) => void; label?: string; disabled?: boolean; id?: string }) {
  return (
    <label class="chk-wrap" classList={{ dis: !!props.disabled }}>
      <input type="checkbox" id={props.id} checked={props.checked} disabled={props.disabled} onChange={(e) => props.onChange(e.currentTarget.checked)} />
      <span class="chk" classList={{ on: props.checked }} />
      <Show when={props.label}><span>{props.label}</span></Show>
    </label>
  );
}

export interface Option<V extends string | number> { value: V; label: string; disabled?: string | false; detail?: string; }

/** Déroulant : bouton au format de la maquette (.dd) ouvrant un menu maison. */
export function Select<V extends string | number>(props: {
  value: V;
  options: Option<V>[];
  onChange: (v: V) => void;
  class?: string;
  mono?: boolean;
  title?: string;
  minWidth?: number;
  label?: JSX.Element;
}) {
  const current = () => props.options.find((o) => o.value === props.value);
  return (
    <button
      class={`dd ${props.class ?? ''}`}
      style={{ 'font-family': props.mono ? 'var(--f-mono)' : undefined, 'min-width': props.minWidth ? `${props.minWidth}px` : undefined }}
      title={props.title}
      aria-haspopup="menu"
      onClick={(e) => {
        const items: MenuItem[] = props.options.map((o) => ({
          label: o.label, checked: o.value === props.value, disabled: o.disabled || undefined, detail: o.detail,
          run: () => props.onChange(o.value),
        }));
        openMenu(items, e.currentTarget, { minWidth: e.currentTarget.getBoundingClientRect().width });
      }}
    >
      <span class="dd-v">{props.label ?? current()?.label ?? String(props.value)}</span>
      <Icon name="chev" size={12} />
    </button>
  );
}

export function NumberInput(props: { value: number; min?: number; max?: number; step?: number; onChange: (v: number) => void; unit?: string; width?: number }) {
  return (
    <span class="num-wrap">
      <input
        class="num-in"
        type="number"
        value={props.value}
        min={props.min}
        max={props.max}
        step={props.step ?? 1}
        style={{ width: `${props.width ?? 80}px` }}
        onChange={(e) => {
          const v = Number(e.currentTarget.value);
          if (!Number.isNaN(v)) props.onChange(v);
        }}
      />
      <Show when={props.unit}><span class="unit">{props.unit}</span></Show>
    </span>
  );
}

export function Spinner(props: { label?: string }) {
  return (
    <span class="spin-wrap">
      <span class="spin" aria-hidden="true" />
      <span class="spin-txt">{props.label ?? '...'}</span>
    </span>
  );
}

/** État vide (UX 7) : texte aligné à gauche dans une colonne de 360 px, actions textuelles. */
export function EmptyState(props: { title: string; detail?: JSX.Element; actions?: { label: string; run: () => void; hint?: string | null; primary?: boolean }[]; children?: JSX.Element; class?: string }) {
  return (
    <div class={`empty ${props.class ?? ''}`}>
      <div class="empty-col">
        <p class="empty-t">{props.title}</p>
        <Show when={props.detail}><p class="empty-d">{props.detail}</p></Show>
        {props.children}
        <Show when={props.actions?.length}>
          <div class="empty-a">
            <For each={props.actions}>
              {(a) => (
                <button class={a.primary ? 'btn primary' : 'btn'} onClick={a.run}>
                  {a.label}
                  <Show when={a.hint}><kbd>{a.hint}</kbd></Show>
                </button>
              )}
            </For>
          </div>
        </Show>
      </div>
    </div>
  );
}
