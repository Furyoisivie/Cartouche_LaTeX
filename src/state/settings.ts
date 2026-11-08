// SPDX-License-Identifier: GPL-3.0-or-later
// Store des réglages : instantané fusionné du cœur (SET-01). Seules les actions ci-dessous écrivent.
import { createStore, reconcile } from 'solid-js/store';
import { settingsSet } from '../ipc/commands';
import type { Settings, SettingsPatch, SettingsScope, SettingsSnapshot } from '../ipc/types';
import { DEFAULT_SETTINGS } from '../ipc/mock/settingsDefaults';

const [snap, setSnap] = createStore<SettingsSnapshot>({
  effective: { ...DEFAULT_SETTINGS },
  defaults: { ...DEFAULT_SETTINGS },
  user: {},
  project: null,
});

export const settings = snap;
export const S = <K extends keyof Settings>(k: K): Settings[K] => snap.effective[k];

export function applySnapshot(s: SettingsSnapshot): void {
  setSnap(reconcile(s));
}

export async function setSetting<K extends keyof Settings>(
  key: K,
  value: Settings[K] | null,
  scope: SettingsScope = 'user',
): Promise<void> {
  await setSettings({ [key]: value } as SettingsPatch, scope);
}

export async function setSettings(patch: SettingsPatch, scope: SettingsScope = 'user'): Promise<void> {
  const next = await settingsSet({ scope, patch });
  applySnapshot(next);
}

/** La valeur diffère-t-elle du défaut au niveau donné ? (filet d'accent dans les Réglages) */
export function isModified(key: keyof Settings, scope: SettingsScope): boolean {
  const lvl = scope === 'user' ? snap.user : snap.project;
  return !!lvl && key in lvl && (lvl as Record<string, unknown>)[key] !== undefined;
}
