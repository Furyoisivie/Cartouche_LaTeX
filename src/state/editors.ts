// SPDX-License-Identifier: GPL-3.0-or-later
// Tampons ouverts, groupes d'éditeurs (2 au plus), onglets, enregistrement conditionnel, modifications externes.
//
// Un groupe possède une seule EditorView ; changer d'onglet fait `view.setState(buffer.state)`. Un fichier
// affiché dans les deux groupes garde UN EditorState source de vérité (celui de la vue primaire, avec
// l'historique) ; la vue secondaire n'a pas d'historique et ses transactions sont relayées (ED-06).
import { batch, createSignal } from 'solid-js';
import { createStore, produce } from 'solid-js/store';
import { Annotation, EditorSelection, EditorState, Transaction, type Text } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { redo, undo } from '@codemirror/commands';
import * as ipc from '../ipc/commands';
import type { Diagnostic, FsChange, IpcError, TextEncoding } from '../ipc/types';
import { decideExternal, guessAgent, metaFromContent, minimalChange, type BufferMeta } from '../editor/buffers';
import { editorExtensions } from '../editor/cm/setup';
import { changedLines, markAgentLines } from '../editor/cm/agentGutter';
import { diagnosticsTransaction } from '../editor/cm/diagnostics';
import { readOnlySlot, tabSlot, wrapSlot } from '../editor/cm/extensionSlots';
import { indentUnit } from '@codemirror/language';
import { notify, statusMessage } from './notifications';
import { S } from './settings';
import { debounce } from '../util/debounce';
import { ask } from '../components/Dialog';
import { basename } from '../util/text';
import { mark } from '../util/perf';

export const SETTINGS_TAB = '@settings';
export const isSpecialTab = (t: string) => t.startsWith('@');

/** Transaction relayée entre vues d'un même tampon */
const syncAnnot = Annotation.define<boolean>();
/** Rechargement depuis le disque (pas une saisie de l'utilisateur) */
export const remoteAnnot = Annotation.define<string>();

interface Buffer {
  rel: string;
  state: EditorState;
  savedDoc: Text;
  primary: EditorView | null;
  secondaries: Set<EditorView>;
  lastReportedVersion: number;
}

export interface Group {
  tabs: string[];
  active: string | null;
  preview: string | null;
}

interface EditorsState {
  meta: Record<string, BufferMeta>;
  groups: Group[];
  activeGroup: number;
  splitDir: 'vertical' | 'horizontal';
  /** Fichiers récemment fermés (rouvrir l'onglet fermé, palette) */
  closed: string[];
  diagnostics: Record<string, Diagnostic[]>;
  ignored: string[];
}

const [ed, setEd] = createStore<EditorsState>({
  meta: {},
  groups: [{ tabs: [], active: null, preview: null }],
  activeGroup: 0,
  splitDir: 'vertical',
  closed: [],
  diagnostics: {},
  ignored: [],
});
export { ed as editors };

const buffers = new Map<string, Buffer>();
const groupViews: (EditorView | null)[] = [null, null];
const [cursor, setCursor] = createSignal({ line: 1, col: 1, selChars: 0, selLines: 0 });
export { cursor };

// ------------------------------------------------------------------ accès
export const activeGroup = () => ed.groups[ed.activeGroup] ?? ed.groups[0];
export const activeTab = () => activeGroup()?.active ?? null;
export const activeRel = () => {
  const t = activeTab();
  return t && !isSpecialTab(t) ? t : null;
};
export const activeMeta = () => {
  const r = activeRel();
  return r ? ed.meta[r] : null;
};
export function viewOfGroup(i: number): EditorView | null {
  return groupViews[i];
}
export function activeView(): EditorView | null {
  return activeRel() ? groupViews[ed.activeGroup] : null;
}
export function viewFor(rel: string): EditorView | null {
  const b = buffers.get(rel);
  return b?.primary ?? [...(b?.secondaries ?? [])][0] ?? null;
}
export function bufferText(rel: string): string | null {
  const b = buffers.get(rel);
  if (!b) return null;
  return (b.primary?.state ?? b.state).doc.toString();
}
export function bufferState(rel: string): EditorState | null {
  const b = buffers.get(rel);
  return b ? (b.primary?.state ?? b.state) : null;
}
export const openRels = () => Object.keys(ed.meta);
export const isSplit = () => ed.groups.length > 1;

// ------------------------------------------------------------------ hooks externes (installés par App)
type Hooks = {
  onActiveChanged(rel: string | null): void;
  onCursor(rel: string, line: number, column: number): void;
  onSaved(rel: string): void;
  onDocChanged(rel: string): void;
  activeTerminalProfile(): string | null;
};
let hooks: Hooks = { onActiveChanged() {}, onCursor() {}, onSaved() {}, onDocChanged() {}, activeTerminalProfile: () => null };
export function setEditorHooks(h: Partial<Hooks>): void {
  hooks = { ...hooks, ...h };
}

// ------------------------------------------------------------------ création des états
function createBufferState(rel: string, text: string, withHistory: boolean): EditorState {
  const meta = ed.meta[rel];
  return EditorState.create({
    doc: text,
    extensions: editorExtensions({
      rel,
      withHistory,
      readOnly: meta?.readOnly ?? false,
      wrap: S('editor.wordWrap'),
      tabSize: S('editor.tabSize'),
      insertSpaces: S('editor.insertSpaces'),
      extra: [bufferListener(rel)],
    }),
  });
}

function bufferListener(rel: string) {
  return EditorView.updateListener.of((u) => {
    if (u.docChanged) {
      const b = buffers.get(rel);
      if (!b) return;
      const doc = u.state.doc;
      const dirty = !doc.eq(b.savedDoc);
      const meta = ed.meta[rel];
      if (meta) {
        batch(() => {
          setEd('meta', rel, 'version', (v) => v + 1);
          if (meta.dirty !== dirty) setEd('meta', rel, 'dirty', dirty);
          // Un onglet d'aperçu modifié devient permanent
          ed.groups.forEach((g, gi) => g.preview === rel && setEd('groups', gi, 'preview', null));
        });
      }
      hooks.onDocChanged(rel);
      scheduleReport();
      scheduleAutoSave(rel);
    }
    if ((u.selectionSet || u.docChanged || u.focusChanged) && u.view.hasFocus) {
      const sel = u.state.selection.main;
      const line = u.state.doc.lineAt(sel.head);
      const { displayColumn } = colHelpers;
      setCursor({
        line: line.number,
        col: displayColumn(line.text, sel.head - line.from),
        selChars: u.state.selection.ranges.reduce((n, r) => n + (r.to - r.from), 0),
        selLines: sel.empty ? 0 : u.state.doc.lineAt(sel.to).number - line.number + 1,
      });
      hooks.onCursor(rel, line.number, sel.head - line.from);
      scheduleReport();
    }
  });
}
import { displayColumn } from '../util/utf16';
const colHelpers = { displayColumn };

/** Vue d'un groupe : créée par EditorGroup.tsx. */
export function registerGroupView(i: number, view: EditorView | null): void {
  groupViews[i] = view;
}

/** Relais des transactions d'une vue secondaire vers la primaire et inversement. */
export function dispatchFor(view: EditorView, tr: Transaction): void {
  view.update([tr]);
  const rel = relOfView(view);
  if (!rel || !tr.changes || tr.changes.empty || tr.annotation(syncAnnot)) return;
  const b = buffers.get(rel)!;
  const others = [b.primary, ...b.secondaries].filter((v): v is EditorView => !!v && v !== view);
  for (const o of others) {
    o.dispatch({ changes: tr.changes, annotations: [syncAnnot.of(true), Transaction.addToHistory.of(view === b.primary ? false : !tr.annotation(Transaction.remote))] });
  }
}
const viewRel = new WeakMap<EditorView, string>();
function relOfView(v: EditorView): string | null {
  return viewRel.get(v) ?? null;
}

/** Affiche un tampon dans la vue d'un groupe. */
function attach(groupIndex: number, rel: string | null): void {
  const view = groupViews[groupIndex];
  if (!view) return;
  const prev = viewRel.get(view);
  if (prev === rel) return;
  if (prev) detach(view, prev);
  if (!rel || isSpecialTab(rel)) {
    viewRel.delete(view);
    return;
  }
  const b = buffers.get(rel);
  if (!b) return;
  viewRel.set(view, rel);
  if (!b.primary) {
    b.primary = view;
    view.setState(b.state);
  } else {
    b.secondaries.add(view);
    const st = createBufferState(rel, b.primary.state.doc.toString(), false);
    view.setState(st.update({ selection: b.primary.state.selection }).state);
    view.dispatch(diagnosticsTransaction(view.state, visibleDiagnostics(rel)));
  }
  const { scrollTop, selection } = restoredView.get(rel) ?? {};
  if (selection && view.state.doc.length >= selection.head) {
    view.dispatch({ selection: EditorSelection.cursor(selection.head) });
    restoredView.delete(rel);
  }
  requestAnimationFrame(() => {
    if (scrollTop !== undefined) view.scrollDOM.scrollTop = scrollTop;
  });
}
function detach(view: EditorView, rel: string): void {
  const b = buffers.get(rel);
  viewRel.delete(view);
  if (!b) return;
  if (b.primary === view) {
    b.state = view.state;
    b.primary = null;
    // Une vue secondaire restante devient primaire avec l'état canonique (historique compris).
    const next = [...b.secondaries][0];
    if (next) {
      b.secondaries.delete(next);
      const sel = next.state.selection;
      b.primary = next;
      next.setState(b.state.update({ selection: sel }).state);
    }
  } else b.secondaries.delete(view);
}
/** Position restaurée depuis workspace.json */
const restoredView = new Map<string, { scrollTop?: number; selection?: { head: number } }>();

export function syncGroupViews(): void {
  ed.groups.forEach((g, i) => attach(i, g.active));
}

// ------------------------------------------------------------------ ouverture
export interface OpenOptions {
  line?: number;
  column?: number;
  group?: number;
  preview?: boolean;
  focus?: boolean;
  /** Sélectionne `length` caractères à partir de la colonne */
  length?: number;
  /** Pas d'entrée dans l'historique de navigation */
  noHistory?: boolean;
  center?: boolean;
}

export async function openFile(rel: string, o: OpenOptions = {}): Promise<EditorView | null> {
  if (!o.noHistory) pushNav();
  const gi = o.group ?? ed.activeGroup;
  if (!buffers.has(rel)) {
    let fc;
    try {
      fc = await ipc.fsReadFile({ rel });
    } catch (e) {
      const err = e as IpcError;
      if (err.code === 'binary') statusMessage(`${basename(rel)} : fichier binaire, ouverture impossible dans l'éditeur.`);
      else notify('error', err.message);
      return null;
    }
    if (!buffers.has(rel)) {
      setEd('meta', rel, metaFromContent(fc));
      const b: Buffer = { rel, state: null as unknown as EditorState, savedDoc: null as unknown as Text, primary: null, secondaries: new Set(), lastReportedVersion: -1 };
      buffers.set(rel, b);
      b.state = createBufferState(rel, fc.text, true);
      b.savedDoc = b.state.doc;
      b.state = b.state.update(diagnosticsTransaction(b.state, visibleDiagnostics(rel))).state;
      if (fc.mixedEol) statusMessage(`${basename(rel)} mélange LF et CRLF : enregistré en ${fc.eol.toUpperCase()}.`);
    }
  }
  placeInGroup(gi, rel, !!o.preview);
  const view = groupViews[gi];
  if (view && o.line) revealPos(view, o.line, o.column ?? 0, o.length ?? 0, o.center ?? true);
  if (view && o.focus !== false) requestAnimationFrame(() => view.focus());
  return view;
}

function placeInGroup(gi: number, tab: string, preview: boolean): void {
  if (!ed.groups[gi]) gi = 0;
  setEd(produce((s) => {
    const g = s.groups[gi];
    if (!g.tabs.includes(tab)) {
      if (preview && g.preview && g.preview !== tab && !s.meta[g.preview]?.dirty) {
        const i = g.tabs.indexOf(g.preview);
        const old = g.preview;
        g.tabs.splice(i, 1, tab);
        queueMicrotask(() => maybeDisposeBuffer(old));
      } else {
        const i = g.active ? g.tabs.indexOf(g.active) + 1 : g.tabs.length;
        g.tabs.splice(i, 0, tab);
      }
      g.preview = preview ? tab : g.preview === tab ? null : g.preview;
    } else if (!preview && g.preview === tab) g.preview = null;
    g.active = tab;
    s.activeGroup = gi;
  }));
  attach(gi, tab);
  hooks.onActiveChanged(activeRel());
}

export function openSpecialTab(tab: string): void {
  placeInGroup(ed.activeGroup, tab, false);
}

export function revealPos(view: EditorView, line: number, column = 0, length = 0, center = true): void {
  const doc = view.state.doc;
  const l = doc.line(Math.max(1, Math.min(line, doc.lines)));
  const from = Math.min(l.to, l.from + column);
  const to = Math.min(l.to, from + length);
  view.dispatch({
    selection: EditorSelection.range(from, to),
    effects: EditorView.scrollIntoView(from, { y: center ? 'center' : 'nearest' }),
  });
}

export function setActive(gi: number, tab: string): void {
  setEd(produce((s) => {
    s.groups[gi].active = tab;
    s.activeGroup = gi;
  }));
  attach(gi, tab);
  hooks.onActiveChanged(activeRel());
  const v = groupViews[gi];
  if (v && !isSpecialTab(tab)) requestAnimationFrame(() => v.focus());
}
export function focusGroup(gi: number): void {
  if (ed.groups[gi]) setEd('activeGroup', gi);
  hooks.onActiveChanged(activeRel());
}
export function pinTab(gi: number, tab: string): void {
  if (ed.groups[gi]?.preview === tab) setEd('groups', gi, 'preview', null);
}

export function cycleTab(dir: 1 | -1): boolean {
  const g = activeGroup();
  if (!g || g.tabs.length < 2) return false;
  const i = g.tabs.indexOf(g.active ?? '');
  setActive(ed.activeGroup, g.tabs[(i + dir + g.tabs.length) % g.tabs.length]);
  return true;
}

export function moveTab(gi: number, from: number, to: number): void {
  setEd('groups', gi, 'tabs', produce((t) => {
    const [x] = t.splice(from, 1);
    t.splice(to, 0, x);
  }));
}

// ------------------------------------------------------------------ fermeture
async function confirmClose(rels: string[]): Promise<'save' | 'discard' | 'cancel'> {
  const dirty = rels.filter((r) => ed.meta[r]?.dirty);
  if (!dirty.length) return 'discard';
  const names = dirty.map(basename).join(', ');
  const r = await ask(
    dirty.length > 1 ? 'Fichiers non enregistrés' : 'Fichier non enregistré',
    dirty.length > 1 ? `${dirty.length} fichiers ont des modifications non enregistrées : ${names}.` : `${names} a des modifications non enregistrées.`,
    [
      { id: 'cancel', label: 'Annuler' },
      { id: 'discard', label: 'Ne pas enregistrer' },
      { id: 'save', label: 'Enregistrer', primary: true },
    ],
  );
  if (r.id === 'save') {
    for (const d of dirty) if (!(await saveFile(d))) return 'cancel';
    return 'save';
  }
  return r.id as 'discard' | 'cancel';
}

export async function closeTab(gi: number, tab: string, opts: { force?: boolean } = {}): Promise<boolean> {
  const g = ed.groups[gi];
  if (!g) return false;
  const elsewhere = ed.groups.some((x, i) => i !== gi && x.tabs.includes(tab));
  if (!opts.force && !isSpecialTab(tab) && !elsewhere) {
    const c = await confirmClose([tab]);
    if (c === 'cancel') return false;
  }
  const idx = g.tabs.indexOf(tab);
  const nextActive = g.active === tab ? (g.tabs[idx + 1] ?? g.tabs[idx - 1] ?? null) : g.active;
  setEd(produce((s) => {
    const gg = s.groups[gi];
    gg.tabs.splice(gg.tabs.indexOf(tab), 1);
    if (gg.preview === tab) gg.preview = null;
    gg.active = nextActive;
    if (!isSpecialTab(tab)) s.closed = [tab, ...s.closed.filter((x) => x !== tab)].slice(0, 20);
  }));
  attach(gi, nextActive);
  if (!elsewhere) maybeDisposeBuffer(tab);
  // Un groupe vide de droite disparaît
  if (gi > 0 && ed.groups[gi].tabs.length === 0) unsplit();
  hooks.onActiveChanged(activeRel());
  scheduleReport();
  return true;
}

export async function closeTabs(gi: number, tabs: string[]): Promise<void> {
  const c = await confirmClose(tabs.filter((t) => !isSpecialTab(t)));
  if (c === 'cancel') return;
  for (const t of tabs) await closeTab(gi, t, { force: true });
}

function maybeDisposeBuffer(rel: string): void {
  if (isSpecialTab(rel)) return;
  if (ed.groups.some((g) => g.tabs.includes(rel))) return;
  buffers.delete(rel);
  setEd('meta', produce((m) => { delete m[rel]; }));
}

export async function confirmCloseAll(): Promise<boolean> {
  const c = await confirmClose(openRels());
  return c !== 'cancel';
}

export function reopenClosed(): void {
  const r = ed.closed[0];
  if (r) {
    setEd('closed', (c) => c.slice(1));
    void openFile(r);
  }
}

// ------------------------------------------------------------------ scission (ED-06)
export function split(dir: 'vertical' | 'horizontal' = 'vertical'): void {
  if (ed.groups.length > 1) {
    setEd('splitDir', dir);
    return;
  }
  const t = activeTab();
  setEd(produce((s) => {
    s.splitDir = dir;
    s.groups.push({ tabs: t ? [t] : [], active: t, preview: null });
    s.activeGroup = 1;
  }));
  // La vue du groupe 2 est créée au montage ; attach est fait par EditorGroup.
}
export function unsplit(): void {
  if (ed.groups.length < 2) return;
  const v = groupViews[1];
  const rel = v ? viewRel.get(v) : null;
  if (v && rel) detach(v, rel);
  const right = ed.groups[1];
  setEd(produce((s) => {
    for (const t of right.tabs) if (!s.groups[0].tabs.includes(t)) s.groups[0].tabs.push(t);
    s.groups.splice(1, 1);
    s.activeGroup = 0;
  }));
  registerGroupView(1, null);
}

// ------------------------------------------------------------------ enregistrement
function textForSave(rel: string): string {
  const st = bufferState(rel)!;
  let text = st.doc.toString();
  if (S('editor.trimTrailingWhitespace')) text = text.replace(/[ \t]+$/gm, '');
  return text;
}

/** Enregistre un tampon (écriture conditionnelle FS-05). Renvoie `true` si le fichier est à jour sur le disque. */
export async function saveFile(rel: string, opts: { force?: boolean; create?: boolean; encoding?: TextEncoding } = {}): Promise<boolean> {
  const meta = ed.meta[rel];
  const b = buffers.get(rel);
  if (!meta || !b) return false;
  if (meta.readOnly) {
    notify('warning', `${basename(rel)} est en lecture seule.`);
    return false;
  }
  if (meta.diff) {
    statusMessage(`${basename(rel)} : terminez la revue du diff avant d'enregistrer.`);
    return false;
  }
  const st = bufferState(rel)!;
  const text = textForSave(rel);
  const encoding = opts.encoding ?? meta.encoding;
  mark('saveRequested');
  try {
    const res = await ipc.fsWriteFile({
      rel, text, encoding, eol: meta.eol, expectedHash: meta.disk === 'deleted' ? null : meta.hash,
      force: !!opts.force, create: !!opts.create || meta.disk === 'deleted',
    });
    b.savedDoc = st.doc;
    setEd('meta', rel, produce((m) => {
      m.hash = res.hash; m.mtimeMs = res.mtimeMs; m.dirty = !(bufferState(rel)!.doc.eq(st.doc));
      m.encoding = encoding; m.disk = 'ok'; m.autoSaveSuspended = false; m.merging = false;
      if (m.banner && (m.banner.kind === 'conflict' || m.banner.kind === 'deleted' || m.banner.kind === 'encoding')) m.banner = null;
    }));
    hooks.onSaved(rel);
    return true;
  } catch (e) {
    const err = e as IpcError;
    if (err.code === 'conflict') {
      setEd('meta', rel, produce((m) => { m.disk = 'conflict'; m.banner = { kind: 'conflict' }; m.autoSaveSuspended = true; }));
    } else if (err.code === 'encoding') {
      const d = err.details as { line: number } | null;
      setEd('meta', rel, 'banner', { kind: 'encoding', message: err.message, line: d?.line ?? null });
    } else notify('error', `Enregistrement de ${basename(rel)} impossible : ${err.message}`);
    return false;
  }
}

export async function saveActive(): Promise<boolean> {
  const r = activeRel();
  return r ? saveFile(r) : false;
}
/** Enregistre tous les tampons sales ; renvoie false si l'un a échoué (conflit). */
export async function saveAll(): Promise<boolean> {
  let ok = true;
  for (const rel of openRels()) {
    const m = ed.meta[rel];
    if (m?.dirty && !m.diff) ok = (await saveFile(rel)) && ok;
  }
  return ok;
}
export const dirtyCount = () => Object.values(ed.meta).filter((m) => m.dirty).length;

// Enregistrement automatique (editor.autoSave)
const autoTimers = new Map<string, ReturnType<typeof setTimeout>>();
function scheduleAutoSave(rel: string): void {
  if (S('editor.autoSave') !== 'afterDelay') return;
  const m = ed.meta[rel];
  if (!m || m.autoSaveSuspended || m.diff) return;
  clearTimeout(autoTimers.get(rel));
  autoTimers.set(rel, setTimeout(() => {
    if (ed.meta[rel]?.dirty && !ed.meta[rel]?.autoSaveSuspended) void saveFile(rel);
  }, S('editor.autoSaveDelayMs')));
}
export function onFocusChangeAutoSave(): void {
  if (S('editor.autoSave') !== 'onFocusChange') return;
  for (const rel of openRels()) {
    const m = ed.meta[rel];
    if (m?.dirty && !m.autoSaveSuspended && !m.diff) void saveFile(rel);
  }
}

// ------------------------------------------------------------------ modifications externes (FS-08 à FS-10)
export async function handleFsChanges(changes: FsChange[]): Promise<void> {
  for (const c of changes) {
    const rel = c.kind === 'renamed' && c.fromRel && ed.meta[c.fromRel] ? c.fromRel : c.rel;
    const meta = ed.meta[rel];
    if (!meta) continue;
    if (!c.external) {
      if (c.hash) setEd('meta', rel, 'hash', c.hash);
      continue;
    }
    const act = decideExternal(meta, c);
    if (act.action === 'ignore') continue;
    if (act.action === 'deleted') {
      setEd('meta', rel, produce((m) => { m.disk = 'deleted'; m.banner = { kind: 'deleted' }; m.autoSaveSuspended = true; }));
      continue;
    }
    if (act.action === 'conflict') {
      setEd('meta', rel, produce((m) => { m.disk = 'conflict'; m.banner = { kind: 'conflict' }; m.autoSaveSuspended = true; }));
      continue;
    }
    await reloadFromDisk(rel, { agent: guessAgent(hooks.activeTerminalProfile()) });
  }
}

export async function reloadFromDisk(rel: string, opts: { agent?: string; keepBanner?: boolean } = {}): Promise<void> {
  const b = buffers.get(rel);
  if (!b) return;
  let fc;
  try {
    fc = await ipc.fsReadFile({ rel });
  } catch (e) {
    notify('error', (e as IpcError).message);
    return;
  }
  const st = bufferState(rel)!;
  const oldDoc = st.doc;
  previousTexts.set(rel, oldDoc.toString());
  const ch = minimalChange(oldDoc.toString(), fc.text);
  const view = b.primary;
  if (ch) {
    const spec = { changes: ch, annotations: [remoteAnnot.of(opts.agent ?? 'disk'), Transaction.remote.of(true)] };
    if (view) view.dispatch(spec);
    else b.state = b.state.update(spec).state;
  }
  const newState = bufferState(rel)!;
  b.savedDoc = newState.doc;
  const by = opts.agent ?? 'un autre processus';
  const lines = changedLines(oldDoc, newState.doc);
  if (lines.length && opts.agent) {
    const eff = { effects: markAgentLines.of({ lines, by, atMs: Date.now() }) };
    if (view) view.dispatch(eff);
    else b.state = b.state.update(eff).state;
    for (const v of b.secondaries) v.dispatch(eff);
  }
  setEd('meta', rel, produce((m) => {
    m.hash = fc.hash; m.mtimeMs = fc.mtimeMs; m.dirty = false; m.disk = 'ok'; m.encoding = fc.encoding; m.eol = fc.eol;
    m.autoSaveSuspended = false; m.merging = false;
    m.agent = opts.agent ? { by, atMs: Date.now() } : m.agent;
    m.banner = opts.agent ? { kind: 'reloaded', by } : opts.keepBanner ? m.banner : null;
  }));
}

/** Texte avant le dernier rechargement externe ("Voir les changements"). */
const previousTexts = new Map<string, string>();
export const previousText = (rel: string) => previousTexts.get(rel) ?? null;

export function dismissBanner(rel: string): void {
  setEd('meta', rel, 'banner', null);
}
export function setMeta<K extends keyof BufferMeta>(rel: string, k: K, v: BufferMeta[K]): void {
  setEd('meta', rel, k as any, v as any);
}
/** Le texte disque d'un fichier (pour la fusion). */
export async function diskText(rel: string): Promise<{ text: string; hash: string } | null> {
  try {
    const fc = await ipc.fsReadFile({ rel });
    return { text: fc.text, hash: fc.hash };
  } catch {
    return null;
  }
}
export function acceptDiskHash(rel: string, hash: string): void {
  setEd('meta', rel, 'hash', hash);
}

// ------------------------------------------------------------------ diagnostics (ED-12)
export const diagKey = (d: Diagnostic) => `${d.code}|${d.message.replace(/\d+/g, '#').trim()}`;
function visibleDiagnostics(rel: string): Diagnostic[] {
  const ign = new Set(ed.ignored);
  return (ed.diagnostics[rel] ?? []).filter((d) => d.severity === 'error' || !ign.has(diagKey(d)));
}
export function setAllDiagnostics(byRel: Record<string, Diagnostic[]>): void {
  setEd('diagnostics', () => byRel);
  for (const [rel, b] of buffers) {
    const list = visibleDiagnostics(rel);
    if (b.primary) b.primary.dispatch(diagnosticsTransaction(b.primary.state, list));
    else b.state = b.state.update(diagnosticsTransaction(b.state, list)).state;
    for (const v of b.secondaries) v.dispatch(diagnosticsTransaction(v.state, list));
  }
}
export function ignoreDiagnostic(d: Diagnostic): void {
  setEd('ignored', (x) => [...new Set([...x, diagKey(d)])]);
  setAllDiagnostics({ ...ed.diagnostics });
}
export function setIgnored(keys: string[]): void {
  setEd('ignored', keys);
}

// ------------------------------------------------------------------ réglages appliqués aux états
export function reconfigureAll(): void {
  const wrap = S('editor.wordWrap');
  const tab = S('editor.tabSize');
  const unit = S('editor.insertSpaces') ? ' '.repeat(tab) : '\t';
  const effects = [
    wrapSlot.reconfigure(wrap ? EditorView.lineWrapping : []),
    tabSlot.reconfigure([EditorState.tabSize.of(tab), indentUnit.of(unit)]),
  ];
  for (const b of buffers.values()) {
    if (b.primary) b.primary.dispatch({ effects });
    else b.state = b.state.update({ effects }).state;
    for (const v of b.secondaries) v.dispatch({ effects });
  }
}
export function setReadOnly(rel: string, ro: boolean): void {
  const v = viewFor(rel);
  const eff = readOnlySlot.reconfigure([EditorState.readOnly.of(ro), EditorView.editable.of(true)]);
  if (v) v.dispatch({ effects: eff });
}

// ------------------------------------------------------------------ annulation (pile unique, ED-06)
export function undoActive(): boolean {
  const v = activeView();
  if (!v) return false;
  const rel = relOfView(v);
  const b = rel ? buffers.get(rel) : null;
  const target = b?.primary ?? v;
  return undo(target);
}
export function redoActive(): boolean {
  const v = activeView();
  if (!v) return false;
  const rel = relOfView(v);
  const b = rel ? buffers.get(rel) : null;
  return redo(b?.primary ?? v);
}

// ------------------------------------------------------------------ historique de navigation (Alt+Gauche/Droite)
const navBack: { rel: string; pos: number }[] = [];
const navFwd: { rel: string; pos: number }[] = [];
function pushNav(): void {
  const r = activeRel();
  const v = activeView();
  if (!r || !v) return;
  const pos = v.state.selection.main.head;
  const last = navBack[navBack.length - 1];
  if (last && last.rel === r && Math.abs(last.pos - pos) < 2) return;
  navBack.push({ rel: r, pos });
  if (navBack.length > 50) navBack.shift();
  navFwd.length = 0;
}
export async function navigate(dir: -1 | 1): Promise<boolean> {
  const from = dir < 0 ? navBack : navFwd;
  const to = dir < 0 ? navFwd : navBack;
  const target = from.pop();
  if (!target) return false;
  const r = activeRel();
  const v = activeView();
  if (r && v) to.push({ rel: r, pos: v.state.selection.main.head });
  const view = await openFile(target.rel, { noHistory: true });
  if (view) view.dispatch({ selection: { anchor: Math.min(target.pos, view.state.doc.length) }, scrollIntoView: true });
  return true;
}
export { pushNav };

// ------------------------------------------------------------------ rapport d'état au cœur (300 ms)
const sendReport = debounce(() => {
  const buffersReport = openRels().map((rel) => {
    const b = buffers.get(rel)!;
    const m = ed.meta[rel];
    const changed = m.dirty && b.lastReportedVersion !== m.version;
    if (changed) b.lastReportedVersion = m.version;
    return { rel, version: m.version, dirty: m.dirty, text: changed ? bufferText(rel) : null };
  });
  const r = activeRel();
  const v = activeView();
  let selection = null;
  if (r && v && !v.state.selection.main.empty) {
    const st = v.state;
    const ranges = st.selection.ranges.filter((x) => !x.empty).map((x) => {
      const a = st.doc.lineAt(x.from);
      const z = st.doc.lineAt(x.to);
      return { from: { line: a.number, column: x.from - a.from }, to: { line: z.number, column: x.to - z.from } };
    });
    const text = st.selection.ranges.map((x) => st.sliceDoc(x.from, x.to)).join('\n').slice(0, 65536);
    selection = { rel: r, ranges, text };
  }
  ipc.editorStateReport({ activeRel: r, buffers: buffersReport, selection }).catch(() => undefined);
}, 300);
export function scheduleReport(): void {
  sendReport();
}

// ------------------------------------------------------------------ espace de travail
export function editorsSnapshot() {
  const views: Record<string, { head: number; scrollTop: number }> = {};
  for (const [rel, b] of buffers) {
    const v = b.primary;
    const st = v?.state ?? b.state;
    views[rel] = { head: st.selection.main.head, scrollTop: v?.scrollDOM.scrollTop ?? restoredView.get(rel)?.scrollTop ?? 0 };
  }
  return {
    groups: ed.groups.map((g) => ({ tabs: [...g.tabs], active: g.active })),
    activeGroup: ed.activeGroup,
    splitDir: ed.splitDir,
    views,
    ignored: [...ed.ignored],
  };
}
export async function restoreEditors(snap: ReturnType<typeof editorsSnapshot> | undefined): Promise<boolean> {
  if (!snap?.groups?.length) return false;
  for (const [rel, v] of Object.entries(snap.views ?? {})) restoredView.set(rel, { scrollTop: v.scrollTop, selection: { head: v.head } });
  if (snap.ignored) setIgnored(snap.ignored);
  if (snap.groups.length > 1) split(snap.splitDir ?? 'vertical');
  let opened = false;
  for (let gi = 0; gi < snap.groups.length; gi++) {
    const g = snap.groups[gi];
    for (const t of g.tabs) {
      if (isSpecialTab(t)) continue;
      const v = await openFile(t, { group: gi, focus: false, noHistory: true });
      opened = opened || !!v;
    }
    if (g.active && ed.groups[gi]?.tabs.includes(g.active)) setActive(gi, g.active);
  }
  focusGroup(Math.min(snap.activeGroup ?? 0, ed.groups.length - 1));
  return opened;
}

export function resetEditors(): void {
  for (const v of groupViews) if (v) viewRel.delete(v);
  buffers.clear();
  setEd({ meta: {}, groups: [{ tabs: [], active: null, preview: null }], activeGroup: 0, closed: [], diagnostics: {}, ignored: [] });
}
