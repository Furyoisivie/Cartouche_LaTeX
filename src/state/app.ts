// SPDX-License-Identifier: GPL-3.0-or-later
// État global de l'application : mode d'écran, surfaces flottantes, informations de démarrage.
import { createStore } from 'solid-js/store';
import type { AppInfo, EnvReport, HardwareInfo, KeybindingsFile } from '../ipc/types';

export type Screen = 'loading' | 'onboarding' | 'welcome' | 'project';
export type PaletteMode = 'commands' | 'files' | 'symbols' | 'labels' | 'line' | 'help';

interface AppState {
  screen: Screen;
  info: AppInfo | null;
  keybindings: KeybindingsFile;
  palette: { open: boolean; mode: PaletteMode; initial: string };
  env: EnvReport | null;
  hardware: HardwareInfo | null;
  /** Onboarding relancé depuis Aide > Vérifier l'environnement */
  onboardingForce: boolean;
  metricsOpen: boolean;
  tecProgress: { received: number; total: number | null } | null;
}

const [app, setApp] = createStore<AppState>({
  screen: 'loading',
  info: null,
  keybindings: { version: 1, profile: 'texstudio', overrides: [] },
  palette: { open: false, mode: 'commands', initial: '' },
  env: null,
  hardware: null,
  onboardingForce: false,
  metricsOpen: false,
  tecProgress: null,
});
export { app, setApp };

export function openPalette(mode: PaletteMode = 'commands', initial?: string): void {
  const prefix = { commands: '>', files: '', symbols: '@', labels: '#', line: ':', help: '?' }[mode];
  setApp('palette', { open: true, mode, initial: initial ?? prefix });
}
export function closePalette(): void {
  setApp('palette', 'open', false);
}
