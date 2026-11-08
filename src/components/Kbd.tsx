// SPDX-License-Identifier: GPL-3.0-or-later
import { Show } from 'solid-js';
import { shortcutFor } from '../keyboard/dispatcher';

/** Touche dessinée : libellé brut, ou raccourci courant d'une commande (KEY-06). */
export function Kbd(props: { keys?: string; command?: string }) {
  const label = () => props.keys ?? (props.command ? shortcutFor(props.command) : null);
  return (
    <Show when={label()}>
      <kbd>{label()}</kbd>
    </Show>
  );
}
