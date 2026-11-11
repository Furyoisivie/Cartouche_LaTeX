// SPDX-License-Identifier: GPL-3.0-or-later
// Boîte de dialogue modale maison (angles vifs, une seule ombre). Remplace confirm() du navigateur.
import { For, Show, createSignal, onCleanup, onMount } from 'solid-js';

export interface DialogButton { id: string; label: string; primary?: boolean; danger?: boolean; }
interface DialogReq {
  title: string;
  message: string;
  detail?: string;
  buttons: DialogButton[];
  input?: { value: string; placeholder?: string; password?: boolean };
  resolve: (r: { id: string; value?: string }) => void;
}
const [current, setCurrent] = createSignal<DialogReq | null>(null);
const queue: DialogReq[] = [];

export function ask(
  title: string,
  message: string,
  buttons: DialogButton[],
  opts: { detail?: string; input?: { value: string; placeholder?: string; password?: boolean } } = {},
): Promise<{ id: string; value?: string }> {
  return new Promise((resolve) => {
    const req: DialogReq = { title, message, buttons, resolve, ...opts };
    if (current()) queue.push(req);
    else setCurrent(req);
  });
}
export async function confirmDialog(title: string, message: string, ok = 'Confirmer', cancel = 'Annuler'): Promise<boolean> {
  const r = await ask(title, message, [{ id: 'cancel', label: cancel }, { id: 'ok', label: ok, primary: true }]);
  return r.id === 'ok';
}
export async function promptDialog(title: string, message: string, value = '', placeholder = ''): Promise<string | null> {
  const r = await ask(title, message, [{ id: 'cancel', label: 'Annuler' }, { id: 'ok', label: 'Valider', primary: true }], { input: { value, placeholder } });
  return r.id === 'ok' ? (r.value ?? '') : null;
}
/** Comme promptDialog mais masque la saisie (clés API, mots de passe). */
export async function secretDialog(title: string, message: string, ok = 'Valider', placeholder = ''): Promise<string | null> {
  const r = await ask(title, message, [{ id: 'cancel', label: 'Annuler' }, { id: 'ok', label: ok, primary: true }], { input: { value: '', placeholder, password: true } });
  return r.id === 'ok' ? (r.value ?? '') : null;
}
export const dialogOpen = () => !!current();

function close(id: string, value?: string) {
  const c = current();
  if (!c) return;
  c.resolve({ id, value });
  setCurrent(queue.shift() ?? null);
}

export function DialogHost() {
  return (
    <Show when={current()}>
      {(c) => {
        let input: HTMLInputElement | undefined;
        let box: HTMLDivElement | undefined;
        const prevFocus = document.activeElement as HTMLElement | null;
        const cancelId = () => c().buttons.find((b) => b.id === 'cancel')?.id ?? c().buttons[0].id;
        const onKey = (e: KeyboardEvent) => {
          if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(cancelId()); }
          if (e.key === 'Enter' && !(e.target instanceof HTMLButtonElement)) {
            e.preventDefault(); e.stopPropagation();
            close(c().buttons.find((b) => b.primary)?.id ?? c().buttons[c().buttons.length - 1].id, input?.value);
          }
        };
        onMount(() => {
          window.addEventListener('keydown', onKey, { capture: true });
          (input ?? box?.querySelector<HTMLButtonElement>('button.primary'))?.focus();
          input?.select();
        });
        onCleanup(() => {
          window.removeEventListener('keydown', onKey, { capture: true });
          prevFocus?.focus?.();
        });
        return (
          <div class="modal-veil" role="presentation">
            <div class="modal" role="dialog" aria-modal="true" aria-label={c().title} ref={box}>
              <div class="modal-h">{c().title}</div>
              <div class="modal-b">
                <p>{c().message}</p>
                <Show when={c().detail}><p class="modal-detail">{c().detail}</p></Show>
                <Show when={c().input}>
                  <input ref={input} class="field-in" type={c().input!.password ? 'password' : 'text'} autocomplete={c().input!.password ? 'off' : undefined} value={c().input!.value} placeholder={c().input!.placeholder ?? ''} />
                </Show>
              </div>
              <div class="modal-f">
                <For each={c().buttons}>
                  {(b) => (
                    <button class={`btn${b.primary ? ' primary' : ''}${b.danger ? ' danger' : ''}`} onClick={() => close(b.id, input?.value)}>
                      {b.label}
                    </button>
                  )}
                </For>
              </div>
            </div>
          </div>
        );
      }}
    </Show>
  );
}
