// SPDX-License-Identifier: GPL-3.0-or-later
// Hôte xterm.js 6 (TRM-05 à TRM-10), chargé dynamiquement au premier terminal.
// Une instance Terminal par session, gardée en vie quand le panneau est masqué (fermer le panneau ne tue rien).
import { Terminal, type IDisposable, type ITheme } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import { SearchAddon } from '@xterm/addon-search';
import { Unicode11Addon } from '@xterm/addon-unicode11';
import { WebLinksAddon } from '@xterm/addon-web-links';
import '@xterm/xterm/css/xterm.css';
import * as ipc from '../ipc/commands';
import { ptyChannel, ptyDataToBytes } from '../ipc/channels';
import type { PtyData, PtySession } from '../ipc/types';
import { S } from '../state/settings';
import { markUnread } from '../state/terminal';
import { project } from '../state/project';
import { openFile } from '../state/editors';
import { classifyTermKey } from './keys';
import { findFileLinks, toProjectRel } from './links';
import { confirmDialog } from '../components/Dialog';
import { isMock } from '../ipc/transport';

interface Entry {
  term: Terminal;
  fit: FitAddon;
  search: SearchAddon;
  el: HTMLDivElement;
  disposables: IDisposable[];
  ro: ResizeObserver | null;
  webgl: { dispose(): void } | null;
  resizeTimer: ReturnType<typeof setTimeout> | null;
  lastSize: { cols: number; rows: number };
}
const entries = new Map<string, Entry>();
let fontDelta = 0;

/** Palette xterm tirée des jetons CSS (UI-06 : recalculée au changement de thème). */
export function themeFromTokens(): ITheme {
  const cs = getComputedStyle(document.documentElement);
  const v = (n: string) => cs.getPropertyValue(n).trim();
  const darkTheme = (cs.getPropertyValue('color-scheme').trim() || 'light') === 'dark';
  return {
    background: v('--term-bg'),
    foreground: v('--fg'),
    cursor: v('--fg'),
    cursorAccent: v('--term-bg'),
    selectionBackground: v('--sel'),
    black: darkTheme ? '#2B2F35' : '#1C2026',
    red: v('--err'),
    green: v('--ok'),
    yellow: v('--warn'),
    blue: v('--info'),
    magenta: v('--sx-math'),
    cyan: v('--accent'),
    white: darkTheme ? '#D9DCE1' : '#B9BFC5',
    brightBlack: v('--fg-3'),
    brightRed: v('--sx-num'),
    brightGreen: v('--sx-key'),
    brightYellow: v('--sx-env'),
    brightBlue: v('--sx-cmd'),
    brightMagenta: v('--sx-spec'),
    brightCyan: v('--accent'),
    brightWhite: darkTheme ? '#FFFFFF' : '#5F6772',
  };
}

function fontFamily() {
  const f = S('terminal.fontFamily') ?? S('editor.fontFamily');
  return `"${f}", "IBM Plex Mono", "Cascadia Mono", Consolas, monospace`;
}

function createTerminal(sessionId: string): Entry {
  const term = new Terminal({
    allowProposedApi: true,
    fontFamily: fontFamily(),
    fontSize: S('terminal.fontSize') + fontDelta,
    lineHeight: 1.2,
    scrollback: S('terminal.scrollback'),
    cursorBlink: false,
    cursorStyle: 'block',
    theme: themeFromTokens(),
    allowTransparency: false,
    drawBoldTextInBrightColors: false,
    macOptionIsMeta: false,
    rightClickSelectsWord: true,
    windowsPty: { backend: 'conpty' },
  });
  const fit = new FitAddon();
  const search = new SearchAddon();
  term.loadAddon(fit);
  term.loadAddon(search);
  const uni = new Unicode11Addon();
  term.loadAddon(uni);
  term.unicode.activeVersion = '11';
  term.loadAddon(new WebLinksAddon((e, uri) => {
    e.preventDefault();
    void openUrlConfirmed(uri);
  }));
  const el = document.createElement('div');
  el.className = 'xterm-host';
  el.dataset.session = sessionId;
  const entry: Entry = { term, fit, search, el, disposables: [], ro: null, webgl: null, resizeTimer: null, lastSize: { cols: 80, rows: 24 } };

  // Liens fichier.tex:42
  entry.disposables.push(term.registerLinkProvider({
    provideLinks(y, cb) {
      const line = term.buffer.active.getLine(y - 1)?.translateToString(true) ?? '';
      const links = findFileLinks(line).map((l) => ({
        range: { start: { x: l.start + 1, y }, end: { x: l.end, y } },
        text: l.text,
        decorations: { underline: true, pointerCursor: true },
        activate: () => {
          const rel = toProjectRel(l.path, project.info?.rootDir ?? null);
          if (rel) void openFile(rel, { line: l.line, column: l.column ? l.column - 1 : 0 });
        },
      }));
      cb(links.length ? links : undefined);
    },
  }));

  // Clavier (TRM-07)
  term.attachCustomKeyEventHandler((e) => {
    const act = classifyTermKey(e, term.hasSelection());
    if (act === 'copy') {
      if (e.type === 'keydown') {
        void navigator.clipboard?.writeText(term.getSelection());
        term.clearSelection();
      }
      e.preventDefault();
      return false;
    }
    if (act === 'paste') {
      if (e.type === 'keydown') {
        e.preventDefault();
        void pasteInto(sessionId, term);
      }
      return false;
    }
    if (act === 'app') return false; // laisse le répartiteur global traiter la touche
    return true;
  });
  entry.disposables.push(term.onData((d) => void ipc.ptyWrite({ sessionId, data: d }).catch(() => undefined)));
  entry.disposables.push(term.onBinary((d) => void ipc.ptyWrite({ sessionId, data: d }).catch(() => undefined)));
  entries.set(sessionId, entry);
  return entry;
}

async function pasteInto(sessionId: string, term: Terminal) {
  let text = '';
  try {
    text = await navigator.clipboard.readText();
  } catch {
    return;
  }
  if (!text) return;
  if (S('terminal.confirmMultilinePaste') && /\r?\n./.test(text.trimEnd())) {
    const n = text.trimEnd().split(/\r?\n/).length;
    if (!(await confirmDialog('Coller plusieurs lignes', `Le texte collé contient ${n} lignes : chaque ligne peut être exécutée par le shell.`, 'Coller'))) return;
  }
  term.paste(text);
  void sessionId;
}

async function openUrlConfirmed(uri: string) {
  if (!(await confirmDialog('Ouvrir le lien', `Ouvrir ${uri} dans le navigateur ?`, 'Ouvrir'))) return;
  if (isMock()) window.open(uri, '_blank', 'noopener');
  else (await import('@tauri-apps/plugin-opener')).openUrl(uri);
}

function onData(sessionId: string) {
  return (d: PtyData) => {
    const e = entries.get(sessionId);
    if (!e) return;
    e.term.write(ptyDataToBytes(d));
    markUnread(sessionId);
  };
}

/** Démarre une session. Le terminal xterm est créé une fois l'identifiant connu ; la sortie arrivée avant
 *  est mise en tampon puis rejouée. `replaceId` (Relancer) réutilise l'instance pour garder l'historique. */
export async function spawnSession(profileId: string, argsOverride: string[] | null, replaceId?: string): Promise<{ session: PtySession }> {
  let realId: string | null = null;
  const early: PtyData[] = [];
  const ch = await ptyChannel((d) => {
    if (realId) onData(realId)(d);
    else early.push(d);
  });
  const old = replaceId ? entries.get(replaceId) : undefined;
  const size = old?.lastSize ?? lastKnownSize;
  const session = await ipc.ptySpawn({ profileId, cols: size.cols, rows: size.rows, argsOverride }, ch);
  realId = session.sessionId;
  if (old && replaceId) {
    old.disposables.forEach((x) => x.dispose());
    entries.delete(replaceId);
    old.disposables = [
      old.term.onData((d) => void ipc.ptyWrite({ sessionId: realId!, data: d }).catch(() => undefined)),
      old.term.onBinary((d) => void ipc.ptyWrite({ sessionId: realId!, data: d }).catch(() => undefined)),
    ];
    old.el.dataset.session = realId;
    entries.set(realId, old);
    old.term.write('\r\n');
  } else createTerminal(realId);
  early.forEach((d) => onData(realId!)(d));
  return { session };
}
let lastKnownSize = { cols: 120, rows: 12 };

/** Rattachement après rechargement (TRM-09) : nouveau canal et 256 Kio de sortie. */
export async function attachSession(sessionId: string): Promise<void> {
  const entry = entries.get(sessionId) ?? createTerminal(sessionId);
  const ch = await ptyChannel(onData(sessionId));
  const r = await ipc.ptyAttach({ sessionId }, ch);
  if (r.backlog) entry.term.write(r.backlog);
}

/** Monte le terminal d'une session dans un conteneur (ou le déplace). */
export function mountSession(sessionId: string, container: HTMLElement): void {
  const e = entries.get(sessionId);
  if (!e) return;
  if (e.el.parentElement !== container) {
    container.replaceChildren(e.el);
    if (!e.term.element) {
      e.term.open(e.el);
      void enableWebgl(e);
    }
  }
  e.ro?.disconnect();
  e.ro = new ResizeObserver(() => {
    if (e.resizeTimer) clearTimeout(e.resizeTimer);
    e.resizeTimer = setTimeout(() => fitSession(sessionId), 50);
  });
  e.ro.observe(container);
  requestAnimationFrame(() => fitSession(sessionId));
}

function fitSession(sessionId: string) {
  const e = entries.get(sessionId);
  if (!e || !e.el.isConnected || e.el.clientWidth < 20) return;
  try {
    e.fit.fit();
  } catch {
    return;
  }
  const { cols, rows } = e.term;
  lastKnownSize = { cols, rows };
  if (cols !== e.lastSize.cols || rows !== e.lastSize.rows) {
    e.lastSize = { cols, rows };
    void ipc.ptyResize({ sessionId, cols, rows }).catch(() => undefined);
  }
}

async function enableWebgl(e: Entry) {
  const mode = S('terminal.webgl');
  if (mode === 'off') return;
  if (mode === 'auto' && S('performance.preset') === 'portable') {
    const hw = (await import('../state/app')).app.hardware;
    if (hw && hw.gpus.every((g) => g.integrated) && hw.powerSaver) return;
  }
  try {
    const { WebglAddon } = await import('@xterm/addon-webgl');
    const addon = new WebglAddon();
    addon.onContextLoss(() => {
      addon.dispose();
      e.webgl = null;
    });
    e.term.loadAddon(addon);
    e.webgl = addon;
  } catch {
    /* repli canvas/DOM automatique */
  }
}

export function focusSession(sessionId: string): void {
  entries.get(sessionId)?.term.focus();
}
export function disposeSession(sessionId: string): void {
  const e = entries.get(sessionId);
  if (!e) return;
  e.ro?.disconnect();
  e.disposables.forEach((x) => x.dispose());
  e.webgl?.dispose();
  e.term.dispose();
  e.el.remove();
  entries.delete(sessionId);
}
export function writeNote(sessionId: string, text: string): void {
  entries.get(sessionId)?.term.write(`\r\n\x1b[2m${text}\x1b[0m\r\n`);
}
export function openSearch(sessionId: string): void {
  const e = entries.get(sessionId);
  if (!e) return;
  const q = e.term.getSelection() || prompt('Rechercher dans le terminal') || '';
  if (q) e.search.findNext(q, { caseSensitive: false });
}
export function findInSession(sessionId: string, q: string, dir: 1 | -1): boolean {
  const e = entries.get(sessionId);
  if (!e || !q) return false;
  return dir > 0 ? e.search.findNext(q) : e.search.findPrevious(q);
}

/** Applique thème, police et défilement à toutes les sessions (changement de thème ou de réglage). */
export function refreshAll(): void {
  const theme = themeFromTokens();
  for (const [id, e] of entries) {
    e.term.options.theme = theme;
    e.term.options.fontFamily = fontFamily();
    e.term.options.fontSize = S('terminal.fontSize') + fontDelta;
    e.term.options.scrollback = S('terminal.scrollback');
    fitSession(id);
  }
}
export function zoom(dir: 1 | -1 | 0): void {
  fontDelta = dir === 0 ? 0 : Math.max(-5, Math.min(19, fontDelta + dir));
  refreshAll();
}

/** Accès de test (mode simulé uniquement) : texte visible du tampon d'une session. */
if (isMock() && typeof window !== 'undefined') {
  (window as any).__cartoucheTerm = {
    text(id?: string): string {
      const e = id ? entries.get(id) : [...entries.values()].pop();
      if (!e) return '';
      const b = e.term.buffer.active;
      const out: string[] = [];
      for (let i = 0; i < b.length; i++) out.push(b.getLine(i)?.translateToString(true) ?? '');
      return out.join('\n');
    },
  };
}
