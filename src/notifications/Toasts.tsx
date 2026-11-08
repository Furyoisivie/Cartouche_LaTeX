// SPDX-License-Identifier: GPL-3.0-or-later
// Notifications : toasts en bas à droite (angles vifs, filet de sévérité à gauche) et centre de notifications.
import { For, Show } from 'solid-js';
import { Portal } from 'solid-js/web';
import { Icon } from '../components/Icon';
import { dismissToast, notifications, removeNotification, runNotificationAction, toggleCenter } from '../state/notifications';
import { fmtRelative } from '../util/text';

const GLYPH = { info: 'g-info', success: 'g-ok', warning: 'g-warn', error: 'g-err' } as const;

export function Toasts() {
  const visible = () => notifications.items.filter((n) => n.toast).slice(0, 4);
  return (
    <Portal>
      <div class="toasts" aria-live="polite">
        <For each={visible()}>
          {(n) => (
            <div class={`toast ${n.level}`} role={n.level === 'error' ? 'alert' : 'status'}>
              <span class={`g ${GLYPH[n.level]}`} />
              <div class="toast-b">
                <p>{n.message}</p>
                <Show when={n.detail}><p class="toast-d">{n.detail}</p></Show>
                <Show when={n.progress !== null}><div class="progress"><i style={{ width: `${Math.round((n.progress ?? 0) * 100)}%` }} /></div></Show>
                <Show when={n.actions.length}>
                  <div class="toast-a"><For each={n.actions}>{(a) => <button class="lnk" onClick={() => runNotificationAction(n, a.id)}>{a.label}</button>}</For></div>
                </Show>
              </div>
              <button class="ibtn" aria-label="Fermer" onClick={() => dismissToast(n.id)}><Icon name="x" size={12} /></button>
            </div>
          )}
        </For>
      </div>
    </Portal>
  );
}

export function NotificationCenter() {
  return (
    <Show when={notifications.centerOpen}>
      <Portal>
        <div class="menu-layer" onMouseDown={() => toggleCenter(false)}>
          <div class="ncenter" role="dialog" aria-label="Notifications" onMouseDown={(e) => e.stopPropagation()}>
            <div class="phead">Notifications<span class="grow" /><button class="lnk" onClick={() => notifications.items.forEach((n) => removeNotification(n.id))}>Tout effacer</button></div>
            <Show when={notifications.items.length} fallback={<p class="panel-empty">Aucune notification.</p>}>
              <For each={notifications.items}>
                {(n) => (
                  <div class="nrow">
                    <span class={`g ${GLYPH[n.level]}`} />
                    <div class="toast-b">
                      <p>{n.message}</p>
                      <p class="toast-d">{fmtRelative(n.createdAtMs)}{n.detail ? `, ${n.detail}` : ''}</p>
                      <Show when={n.actions.length}><div class="toast-a"><For each={n.actions}>{(a) => <button class="lnk" onClick={() => runNotificationAction(n, a.id)}>{a.label}</button>}</For></div></Show>
                    </div>
                    <button class="ibtn" aria-label="Retirer" onClick={() => removeNotification(n.id)}><Icon name="x" size={12} /></button>
                  </div>
                )}
              </For>
            </Show>
          </div>
        </div>
      </Portal>
    </Show>
  );
}
