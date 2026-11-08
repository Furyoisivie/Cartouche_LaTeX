// SPDX-License-Identifier: GPL-3.0-or-later
// Disposition de la fenêtre : volets, proportions, préréglages (UX 4), assistant colonne ou onglet (UI-03).
import { createStore, produce } from 'solid-js/store';
import { createMemo, createRoot, createSignal } from 'solid-js';
import { settings } from './settings';

export type SideView = 'files' | 'outline' | 'search';
export type BottomTab = 'terminal' | 'problems' | 'log' | 'ai';
export type DockTab = 'pdf' | 'assistant' | 'terminal';
export type Preset = 'writing' | 'debug' | 'agent' | 'review';

export interface LayoutState {
  sideView: SideView;
  sideOpen: boolean;
  sideWidth: number;
  bottomOpen: boolean;
  bottomHeight: number;
  bottomMax: boolean;
  bottomTab: BottomTab;
  /** Part de l'éditeur dans (éditeur + dock), 0..1 */
  editorFrac: number;
  chatWidth: number;
  /** Assistant masqué explicitement en mode colonne */
  chatHidden: boolean;
  dockTab: DockTab;
  terminalInDock: boolean;
  preset: Preset;
  focus: boolean;
  fullscreen: boolean;
  pdfFullscreen: boolean;
  openFilesOpen: boolean;
  menuAlt: boolean;
}

export const MIN = { side: 160, editor: 360, pdf: 280, chat: 260, bottom: 96 };

const [winW, setWinW] = createSignal(typeof window !== 'undefined' ? window.innerWidth : 1440);
const [winH, setWinH] = createSignal(typeof window !== 'undefined' ? window.innerHeight : 900);
export { winW, winH };

function defaultSideWidth(w: number) {
  return w >= 2200 ? 280 : w >= 1600 ? 240 : w >= 1400 ? 208 : 200;
}
function defaultChatWidth(w: number) {
  return w >= 2200 ? 366 : w >= 1600 ? 320 : 272;
}

const [layout, setLayout] = createStore<LayoutState>({
  sideView: 'outline',
  sideOpen: true,
  sideWidth: defaultSideWidth(winW()),
  bottomOpen: winW() >= 1400 && winH() > 820,
  bottomHeight: winH() >= 1300 ? 300 : winH() > 820 ? 212 : 156,
  bottomMax: false,
  bottomTab: 'terminal',
  editorFrac: 0.5,
  chatWidth: defaultChatWidth(winW()),
  chatHidden: false,
  dockTab: 'pdf',
  terminalInDock: false,
  preset: 'writing',
  focus: false,
  fullscreen: false,
  pdfFullscreen: false,
  openFilesOpen: false,
  menuAlt: false,
});
export { layout, setLayout };

// ---- Assistant : colonne à partir de 1400 px, onglet en dessous, hystérésis de 40 px (UI-03)
let lastAuto: 'column' | 'tab' = winW() >= 1400 ? 'column' : 'tab';
export function autoAssistantMode(width: number, prev: 'column' | 'tab'): 'column' | 'tab' {
  if (prev === 'column') return width < 1400 - 40 ? 'tab' : 'column';
  return width >= 1400 + 40 ? 'column' : 'tab';
}

export const assistantMode = createRoot(() =>
  createMemo<'column' | 'tab' | 'hidden'>(() => {
    const forced = settings.effective['layout.assistantMode'];
    if (layout.focus) return 'hidden';
    if (forced === 'column' || forced === 'tab' || forced === 'hidden') return forced;
    lastAuto = autoAssistantMode(winW(), lastAuto);
    return lastAuto;
  }),
);

export const chatColumnVisible = () => assistantMode() === 'column' && !layout.chatHidden;
export const isCompactWidth = () => winW() < 1200;

export function onWindowResize(): void {
  setWinW(window.innerWidth);
  setWinH(window.innerHeight);
}

export function setSideView(v: SideView): void {
  if (layout.sideOpen && layout.sideView === v) setLayout('sideOpen', false);
  else setLayout({ sideView: v, sideOpen: true });
}
export function toggleSide(): void {
  setLayout('sideOpen', !layout.sideOpen);
}
export function showBottom(tab?: BottomTab): void {
  setLayout(produce((s) => {
    s.bottomOpen = true;
    if (tab) s.bottomTab = tab;
  }));
}
export function toggleBottom(): void {
  setLayout('bottomOpen', !layout.bottomOpen);
}
export function setDockTab(t: DockTab): void {
  setLayout('dockTab', t);
}

/** Ouvre l'assistant (colonne ou onglet du dock). */
export function revealAssistant(): void {
  if (assistantMode() === 'tab') setLayout('dockTab', 'assistant');
  else setLayout('chatHidden', false);
}
export function assistantShown(): boolean {
  const m = assistantMode();
  if (m === 'column') return !layout.chatHidden;
  if (m === 'tab') return layout.dockTab === 'assistant';
  return false;
}

export function resetProportion(which: 'side' | 'editor' | 'chat' | 'bottom'): void {
  const w = winW();
  if (which === 'side') setLayout('sideWidth', defaultSideWidth(w));
  if (which === 'editor') setLayout('editorFrac', layout.preset === 'review' ? 0.4 : 0.5);
  if (which === 'chat') setLayout('chatWidth', defaultChatWidth(w));
  if (which === 'bottom') setLayout('bottomHeight', layout.preset === 'debug' ? Math.round(winH() * 0.4) : 212);
}

export const PRESET_LABELS: Record<Preset, string> = {
  writing: 'Rédaction',
  debug: 'Mise au point',
  agent: 'Agent',
  review: 'Relecture',
};

export function applyPreset(p: Preset): void {
  const w = winW();
  const h = winH();
  setLayout(produce((s) => {
    s.preset = p;
    s.focus = false;
    s.terminalInDock = false;
    s.editorFrac = 0.5;
    s.sideWidth = defaultSideWidth(w);
    switch (p) {
      case 'writing':
        s.sideOpen = true; s.sideView = 'outline'; s.dockTab = 'pdf';
        s.bottomOpen = w >= 1400 && h > 820; s.bottomHeight = h > 820 ? 212 : 156; s.chatHidden = false;
        break;
      case 'debug':
        s.sideOpen = true; s.dockTab = 'pdf'; s.bottomOpen = true; s.bottomHeight = Math.round((h - 54) * 0.4);
        s.bottomTab = 'problems'; s.chatHidden = true;
        break;
      case 'agent':
        s.terminalInDock = true; s.dockTab = 'terminal'; s.bottomOpen = false; s.chatHidden = true;
        break;
      case 'review':
        s.sideOpen = false; s.editorFrac = 0.4; s.dockTab = 'pdf'; s.bottomOpen = false; s.chatHidden = true;
        break;
    }
  }));
}

export function toggleFocus(): void {
  setLayout('focus', !layout.focus);
}

// ---- Persistance (workspace.json)
export function layoutSnapshot() {
  const { sideView, sideOpen, sideWidth, bottomOpen, bottomHeight, bottomTab, editorFrac, chatWidth, chatHidden, dockTab, terminalInDock, preset } = layout;
  return { sideView, sideOpen, sideWidth, bottomOpen, bottomHeight, bottomTab, editorFrac, chatWidth, chatHidden, dockTab, terminalInDock, preset };
}
export function restoreLayout(v: Partial<LayoutState> | undefined): void {
  if (!v || typeof v !== 'object') return;
  setLayout(produce((s) => {
    for (const k of Object.keys(v) as (keyof LayoutState)[]) {
      if (k in s) (s as any)[k] = (v as any)[k];
    }
  }));
}
