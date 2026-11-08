// SPDX-License-Identifier: GPL-3.0-or-later
// Notifications : celles du cœur (app://notify) et celles du frontend. Même id = mise à jour.
import { createStore, produce } from 'solid-js/store';
import { appNotifyAction } from '../ipc/commands';
import type { AppNotification, NotificationLevel } from '../ipc/types';

export interface UiNotification extends AppNotification {
  createdAtMs: number;
  read: boolean;
  /** Actions locales (notifications créées par le frontend). */
  local?: Record<string, () => void>;
  toast: boolean;
}

const [state, setState] = createStore<{ items: UiNotification[]; centerOpen: boolean; transient: string | null }>({
  items: [],
  centerOpen: false,
  transient: null,
});
export const notifications = state;

const timers = new Map<string, ReturnType<typeof setTimeout>>();

export function upsertNotification(n: AppNotification, local?: Record<string, () => void>): void {
  setState(
    produce((s) => {
      const i = s.items.findIndex((x) => x.id === n.id);
      const item: UiNotification = { ...n, createdAtMs: Date.now(), read: false, local, toast: true };
      if (i >= 0) s.items[i] = { ...s.items[i], ...item };
      else s.items.unshift(item);
      if (s.items.length > 100) s.items.length = 100;
    }),
  );
  const old = timers.get(n.id);
  if (old) clearTimeout(old);
  if (!n.sticky && n.progress === null) {
    timers.set(
      n.id,
      setTimeout(() => setState('items', (x) => x.id === n.id, 'toast', false), n.level === 'error' ? 9000 : 5000),
    );
  }
}

let seq = 0;
export function notify(
  level: NotificationLevel,
  message: string,
  opts: { detail?: string; actions?: { id: string; label: string; run: () => void }[]; sticky?: boolean; id?: string } = {},
): string {
  const id = opts.id ?? `ui-${++seq}`;
  const local: Record<string, () => void> = {};
  for (const a of opts.actions ?? []) local[a.id] = a.run;
  upsertNotification(
    {
      id, level, source: 'app', message, detail: opts.detail ?? null,
      actions: (opts.actions ?? []).map((a) => ({ id: a.id, label: a.label })), sticky: !!opts.sticky, progress: null,
    },
    local,
  );
  return id;
}

export function runNotificationAction(n: UiNotification, actionId: string): void {
  if (n.local?.[actionId]) n.local[actionId]();
  else appNotifyAction({ id: n.id, actionId }).catch(() => undefined);
  dismissToast(n.id);
}
export function dismissToast(id: string): void {
  setState('items', (x) => x.id === id, 'toast', false);
}
export function removeNotification(id: string): void {
  setState('items', (items) => items.filter((x) => x.id !== id));
}
export function toggleCenter(open?: boolean): void {
  setState('centerOpen', open ?? !state.centerOpen);
  if (state.centerOpen) setState('items', {}, 'read', true);
}
export const unreadCount = () => state.items.filter((x) => !x.read).length;

/** Message transitoire de barre d'état (ex. "Pas de correspondance dans le PDF pour la ligne 12"). */
let transientTimer: ReturnType<typeof setTimeout> | null = null;
export function statusMessage(text: string, ms = 3500): void {
  setState('transient', text);
  if (transientTimer) clearTimeout(transientTimer);
  transientTimer = setTimeout(() => setState('transient', null), ms);
}
