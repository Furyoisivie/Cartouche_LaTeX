// SPDX-License-Identifier: GPL-3.0-or-later
// DiffController (ED-14), réducteur de compilation (CMP-*), contrat IPC du backend simulé (3.4).
import { afterEach, describe, expect, it } from 'vitest';
import { EditorState, Text } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { history, undo } from '@codemirror/commands';
import { diffSlot } from '../../src/editor/cm/extensionSlots';
import { acceptAll, acceptHunk, hasDiff, lineEdits, propose, rejectAll, rejectHunk, remainingChunks } from '../../src/editor/diff/DiffController';
import { announce, initialCompile, reduceCompile } from '../../src/state/compile';
import { COMMAND_NAMES, keybindingsExport, keybindingsImport } from '../../src/ipc/commands';
import { setBackendForTests } from '../../src/ipc/transport';
import { EVENT_NAMES } from '../../src/ipc/events';
import { createMockBackend } from '../../src/ipc/mock';
import { readScenario } from '../../src/ipc/mock/scenarios';
import type { CompileResult, CompileStartedEvent } from '../../src/ipc/types';

const DOC = 'ligne 1\nligne 2\nligne 3\nligne 4\nligne 5\nligne 6\nligne 7';
let views: EditorView[] = [];
const mkView = (doc = DOC) => {
  const v = new EditorView({ state: EditorState.create({ doc, extensions: [history(), diffSlot.of([])] }), parent: document.body });
  views.push(v);
  return v;
};
afterEach(() => {
  views.forEach((v) => v.destroy());
  views = [];
});
const twoHunks = (v: EditorView) => lineEdits(v.state.doc, [
  { startLine: 2, endLine: 2, replacement: 'ligne DEUX\n' },
  { startLine: 6, endLine: 6, replacement: 'ligne SIX' },
]);

describe('DiffController (ED-14)', () => {
  it('lineEdits convertit des lignes 1-based en positions', () => {
    const t = Text.of(['a', 'bb', 'c']);
    expect(lineEdits(t, [{ startLine: 2, endLine: 3, replacement: 'X\n' }])).toEqual([{ from: 2, to: 6, insert: 'X' }]);
  });
  it('tout accepter garde le texte proposé, un seul Ctrl+Z annule', async () => {
    const v = mkView();
    const p = propose(v, { origin: 'assistant', rel: 'a.tex', edits: twoHunks(v), baseVersion: 1, label: 'Proposé par test' });
    expect(hasDiff(v)).toBe(true);
    expect(remainingChunks(v)).toBe(2);
    acceptAll(v);
    expect(await p).toBe('accepted');
    expect(hasDiff(v)).toBe(false);
    expect(v.state.doc.toString()).toContain('ligne DEUX');
    undo(v);
    expect(v.state.doc.toString()).toBe(DOC);
  });
  it('tout rejeter restaure l\'original', async () => {
    const v = mkView();
    const p = propose(v, { origin: 'assistant', rel: 'a.tex', edits: twoHunks(v), baseVersion: 1 });
    rejectAll(v);
    expect(await p).toBe('rejected');
    expect(v.state.doc.toString()).toBe(DOC);
  });
  it('par bloc : un accepté, un rejeté donne "partial"', async () => {
    const v = mkView();
    const p = propose(v, { origin: 'assistant', rel: 'a.tex', edits: twoHunks(v), baseVersion: 1 });
    acceptHunk(v);
    expect(remainingChunks(v)).toBe(1);
    rejectHunk(v);
    expect(await p).toBe('partial');
    const txt = v.state.doc.toString();
    expect(txt).toContain('ligne DEUX');
    expect(txt).toContain('ligne 6');
    expect(txt).not.toContain('ligne SIX');
  });
  it('proposition vide : acceptée immédiatement', async () => {
    const v = mkView();
    expect(await propose(v, { origin: 'assistant', rel: 'a.tex', edits: [], baseVersion: 1 })).toBe('accepted');
  });
});

const started = (jobId: string): CompileStartedEvent => ({ jobId, kind: 'build', trigger: 'manual', recipe: 'latexmkPdf', rootRel: 'main.tex', commandLine: 'latexmk', startedAtMs: 1 } as CompileStartedEvent);
const finished = (jobId: string, o: Partial<CompileResult> = {}): CompileResult => ({
  jobId, kind: 'build', trigger: 'manual', recipe: 'latexmkPdf', rootRel: 'main.tex', status: 'success', exitCode: 0, durationMs: 1800,
  finishedAtMs: 10, diagnostics: [], counts: { errors: 0, warnings: 2, badBoxes: 0, infos: 0 },
  pdf: { buildId: 'b1', url: 'x', pdfAbs: 'C:/p/main.pdf', sizeBytes: 1, mtimeMs: 1, stale: false }, synctex: true, logAbs: null, message: null, ...o,
} as CompileResult);

describe('réducteur de compilation', () => {
  it('demande, démarrage, fin réussie', () => {
    let s = reduceCompile(initialCompile(), { type: 'request', trigger: 'manual', atMs: 0 });
    expect(s.phase).toBe('requested');
    s = reduceCompile(s, { type: 'started', ev: started('j1') });
    expect(s.phase).toBe('running');
    s = reduceCompile(s, { type: 'output', ev: { jobId: 'j1', chunk: 'This is pdfTeX' } as never });
    expect(s.liveLog).toBe('This is pdfTeX');
    s = reduceCompile(s, { type: 'finished', ev: finished('j1') });
    expect(s.phase).toBe('success');
    expect(s.lastSuccessPdf).not.toBeNull();
    expect(s.counts.warnings).toBe(2);
    expect(s.announcement).toBe('Compilation réussie en 1,8 seconde, 2 avertissements');
  });
  it('échec avec PDF : le dernier PDF reste affiché ; annulation : compteurs conservés', () => {
    let s = reduceCompile(initialCompile(), { type: 'started', ev: started('j1') });
    s = reduceCompile(s, { type: 'finished', ev: finished('j1', { status: 'failure', counts: { errors: 3, warnings: 0, badBoxes: 0, infos: 0 } }) });
    expect(s.phase).toBe('failure');
    expect(s.lastSuccessPdf).not.toBeNull();
    expect(announce(s.last!)).toBe('Échec de la compilation, 3 erreurs');
    s = reduceCompile(s, { type: 'started', ev: started('j2') });
    s = reduceCompile(s, { type: 'finished', ev: finished('j2', { status: 'cancelled', pdf: null }) });
    expect(s.phase).toBe('cancelled');
    expect(s.counts.errors).toBe(3);
  });
  it('ignore la sortie d\'un autre job ; file d\'attente', () => {
    let s = reduceCompile(initialCompile(), { type: 'started', ev: started('j1') });
    s = reduceCompile(s, { type: 'output', ev: { jobId: 'autre', chunk: 'x' } as never });
    expect(s.liveLog).toBe('');
    s = reduceCompile(s, { type: 'ack', state: 'queued' });
    expect(s.queued).toBe(true);
    s = reduceCompile(s, { type: 'started', ev: started('j2') });
    expect(s.queued).toBe(false);
  });
});

describe('contrat IPC (3.4.2, 3.4.3)', () => {
  it('70 commandes, 21 événements, sans doublon', () => {
    expect(COMMAND_NAMES.length).toBe(70);
    expect(new Set(COMMAND_NAMES).size).toBe(70);
    expect(EVENT_NAMES.length).toBe(21);
    expect(new Set(EVENT_NAMES).size).toBe(21);
  });
  it('le backend simulé implémente toutes les commandes', async () => {
    createMockBackend(readScenario('?scenario=compileSuccess&mockSpeed=50'));
    const handlers = (window as unknown as { __cartoucheMock: { handlers: Record<string, unknown> } }).__cartoucheMock.handlers;
    expect(COMMAND_NAMES.filter((c) => typeof handlers[c] !== 'function')).toEqual([]);
  });
  it('M-1 : import/export des raccourcis sans chemin fourni par le webview', async () => {
    const calls: [string, unknown][] = [];
    const real = createMockBackend(readScenario(''));
    setBackendForTests({ ...real, invoke: <R>(cmd: string, args?: Record<string, unknown>) => { calls.push([cmd, args]); return real.invoke<R>(cmd, args); } });
    expect(await keybindingsImport()).toMatchObject({ version: 1 });
    expect(typeof (await keybindingsExport())).toBe('string');
    expect(calls).toEqual([['keybindings_import', undefined], ['keybindings_export', undefined]]);
  });
  it('erreur IPC typée pour une commande inconnue', async () => {
    const b = createMockBackend(readScenario(''));
    await expect(b.invoke('nope')).rejects.toMatchObject({ code: 'internal' });
  });
});
