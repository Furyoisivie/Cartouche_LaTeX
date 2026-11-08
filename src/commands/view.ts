// SPDX-License-Identifier: GPL-3.0-or-later
// Affichage : volets, préréglages, focus, plein écran, zones (Ctrl+F6), zoom de la zone focalisée, thème.
import { createSignal } from 'solid-js';
import { registerCommands } from '../palette/commandRegistry';
import { openPalette } from '../state/app';
import {
  PRESET_LABELS, applyPreset, assistantMode, layout, revealAssistant, setLayout, setSideView, showBottom, toggleBottom,
  toggleFocus, toggleSide, type Preset,
} from '../state/layout';
import { activeView, cycleTab, isSplit, split, unsplit } from '../state/editors';
import { S, setSetting } from '../state/settings';
import { backend } from '../ipc/transport';
import { pdf, pdfController } from '../state/pdf';
import { editorZoom } from './edit';

const mq = typeof window !== 'undefined' ? window.matchMedia('(prefers-reduced-motion: reduce)') : null;
const [sysReduce, setSysReduce] = createSignal(!!mq?.matches);
mq?.addEventListener('change', (e) => setSysReduce(e.matches));
export function reduceMotion(): boolean {
  const s = S('appearance.reduceMotion');
  return s === 'on' || (s === 'system' && sysReduce());
}

const dark = typeof window !== 'undefined' ? window.matchMedia('(prefers-color-scheme: dark)') : null;
export function effectiveTheme(): 'light' | 'dark' {
  const t = S('appearance.theme');
  if (t === 'light' || t === 'dark') return t;
  return dark?.matches ? 'dark' : 'light';
}
export function toggleTheme(): void {
  void setSetting('appearance.theme', effectiveTheme() === 'dark' ? 'light' : 'dark');
}

export async function toggleFullscreen(): Promise<void> {
  const w = (await backend()).window;
  const fs = !(await w.isFullscreen());
  await w.setFullscreen(fs);
  setLayout('fullscreen', fs);
}

// ---- Zones (KEY-07)
const ZONES = ['titlebar', 'activity', 'side', 'editor', 'pdf', 'assistant', 'bottom', 'status'] as const;
function zoneEl(z: (typeof ZONES)[number]): HTMLElement | null {
  return document.querySelector<HTMLElement>(`[data-zone="${z}"]`);
}
function focusZone(z: (typeof ZONES)[number]): boolean {
  const el = zoneEl(z);
  if (!el || el.offsetParent === null) return false;
  if (z === 'editor') {
    const v = activeView();
    if (v) { v.focus(); return true; }
  }
  const target = el.querySelector<HTMLElement>('[data-focus-target]') ?? el.querySelector<HTMLElement>('button, [tabindex]:not([tabindex="-1"]), input, textarea, .cm-content, .xterm-helper-textarea');
  (target ?? el).focus();
  return true;
}
function currentZone(): number {
  const a = document.activeElement;
  for (let i = 0; i < ZONES.length; i++) if (zoneEl(ZONES[i])?.contains(a)) return i;
  return 3;
}
export function cycleZone(dir: 1 | -1): void {
  let i = currentZone();
  for (let k = 0; k < ZONES.length; k++) {
    i = (i + dir + ZONES.length) % ZONES.length;
    if (focusZone(ZONES[i])) return;
  }
}
export function focusEditor(): boolean {
  const v = activeView();
  if (!v) return false;
  v.focus();
  return true;
}
export function togglePdfFocus(): void {
  const inPdf = zoneEl('pdf')?.contains(document.activeElement);
  if (inPdf) focusEditor();
  else {
    if (layout.dockTab !== 'pdf') setLayout('dockTab', 'pdf');
    requestAnimationFrame(() => pdfController()?.focus());
  }
}

/** Zoom de la zone focalisée (UX 8, Ctrl+= / Ctrl+- / Ctrl+0). */
function zoom(dir: 1 | -1 | 0): void {
  const a = document.activeElement;
  if (zoneEl('pdf')?.contains(a)) {
    const c = pdfController();
    if (c) {
      if (dir === 0) c.setFit('textWidth');
      else c.setZoom(nextZoomOf(dir));
    }
    return;
  }
  if (zoneEl('bottom')?.contains(a) && a?.closest('.xterm')) {
    import('../terminal/XtermHost').then((m) => m.zoom(dir));
    return;
  }
  editorZoom(dir);
}
function nextZoomOf(dir: 1 | -1) {
  const steps = [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4];
  const z = pdf.zoom;
  if (dir > 0) return steps.find((s) => s > z + 0.001) ?? 4;
  return [...steps].reverse().find((s) => s < z - 0.001) ?? 0.25;
}

export function registerViewCommands(): void {
  const presets = (Object.keys(PRESET_LABELS) as Preset[]).map((p) => ({
    id: `layout.${p}`, title: `Disposition : ${PRESET_LABELS[p]}`, category: 'Disposition' as const, run: () => applyPreset(p),
  }));
  registerCommands([
    { id: 'palette.commands', title: 'Palette de commandes', category: 'Affichage', run: () => openPalette('commands'), hidden: true },
    { id: 'palette.quickOpen', title: 'Ouverture rapide de fichier', category: 'Affichage', run: () => openPalette('files') },
    { id: 'palette.symbols', title: 'Aller à un symbole du fichier', category: 'Navigation', run: () => openPalette('symbols') },
    { id: 'palette.labels', title: 'Aller à un label du projet', category: 'Navigation', run: () => openPalette('labels') },
    { id: 'view.nextTab', title: 'Onglet suivant', category: 'Affichage', run: () => cycleTab(1) },
    { id: 'view.prevTab', title: 'Onglet précédent', category: 'Affichage', run: () => cycleTab(-1) },
    { id: 'view.fullscreen', title: 'Plein écran', category: 'Affichage', run: () => void toggleFullscreen() },
    { id: 'view.focusMode', title: 'Mode focus', category: 'Affichage', run: () => toggleFocus() },
    { id: 'view.nextZone', title: 'Zone suivante', category: 'Affichage', run: () => cycleZone(1) },
    { id: 'view.prevZone', title: 'Zone précédente', category: 'Affichage', run: () => cycleZone(-1) },
    { id: 'view.focusEditor', title: "Revenir à l'éditeur", category: 'Affichage', run: () => focusEditor() },
    { id: 'view.togglePdfFocus', title: "Afficher le PDF, basculer le focus entre l'éditeur et le PDF", category: 'Affichage', run: () => togglePdfFocus() },
    { id: 'view.sideFiles', title: 'Barre latérale : Fichiers', category: 'Affichage', run: () => setSideView('files') },
    { id: 'view.sideOutline', title: 'Barre latérale : Structure', category: 'Affichage', run: () => setSideView('outline') },
    { id: 'view.sideSearch', title: 'Barre latérale : Rechercher', category: 'Affichage', run: () => setSideView('search') },
    { id: 'search.project', title: 'Rechercher dans le projet', category: 'Navigation', run: () => { setLayout({ sideView: 'search', sideOpen: true }); requestAnimationFrame(() => document.querySelector<HTMLInputElement>('#project-search')?.focus()); } },
    { id: 'view.toggleSide', title: 'Afficher ou masquer la barre latérale', category: 'Affichage', run: () => toggleSide() },
    { id: 'view.toggleBottom', title: 'Afficher ou masquer le panneau bas', category: 'Affichage', run: () => toggleBottom() },
    { id: 'view.problems', title: "Ouvrir l'onglet Problèmes", category: 'Affichage', run: () => showBottom('problems') },
    { id: 'view.log', title: 'Ouvrir le journal de compilation', category: 'Affichage', run: () => showBottom('log') },
    { id: 'view.aiOutput', title: 'Ouvrir la sortie IA', category: 'Affichage', run: () => showBottom('ai') },
    { id: 'view.split', title: "Scinder l'éditeur (côte à côte)", category: 'Affichage', run: () => split('vertical') },
    { id: 'view.splitDown', title: "Scinder l'éditeur (haut et bas)", category: 'Affichage', run: () => split('horizontal') },
    { id: 'view.unsplit', title: 'Fermer la scission', category: 'Affichage', run: () => unsplit(), disabled: () => (isSplit() ? null : "L'éditeur n'est pas scindé") },
    { id: 'view.zoomIn', title: 'Agrandir (zone active)', category: 'Affichage', run: () => zoom(1) },
    { id: 'view.zoomOut', title: 'Réduire (zone active)', category: 'Affichage', run: () => zoom(-1) },
    { id: 'view.zoomReset', title: 'Taille par défaut (zone active)', category: 'Affichage', run: () => zoom(0) },
    { id: 'view.toggleTheme', title: 'Basculer le thème clair ou sombre', category: 'Affichage', run: () => toggleTheme() },
    { id: 'view.themeSystem', title: 'Thème : système', category: 'Affichage', run: () => void setSetting('appearance.theme', 'system') },
    { id: 'view.toggleRulers', title: 'Afficher ou masquer les règles du PDF', category: 'PDF', run: () => void setSetting('pdf.rulers', !S('pdf.rulers')) },
    { id: 'view.assistantColumn', title: 'Assistant : colonne', category: 'Affichage', run: () => void setSetting('layout.assistantMode', 'column') },
    { id: 'view.assistantTab', title: 'Assistant : onglet du dock', category: 'Affichage', run: () => void setSetting('layout.assistantMode', 'tab') },
    { id: 'view.assistantHidden', title: 'Assistant : masqué', category: 'Affichage', run: () => void setSetting('layout.assistantMode', 'hidden') },
    { id: 'view.assistantAuto', title: 'Assistant : automatique selon la largeur', category: 'Affichage', run: () => void setSetting('layout.assistantMode', 'auto') },
    { id: 'view.metrics', title: 'Développeur : Afficher les mesures', category: 'Développeur', run: () => import('../state/app').then((m) => m.setApp('metricsOpen', !m.app.metricsOpen)) },
    ...presets,
  ]);
  void assistantMode;
  void revealAssistant;
}
