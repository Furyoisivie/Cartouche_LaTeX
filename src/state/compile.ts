// SPDX-License-Identifier: GPL-3.0-or-later
// Machine d'état de l'UI de compilation (CMP-03 à CMP-05, CMP-17), pilotée par les événements compile://*.
// Le réducteur est pur (testé dans tests/unit/compile-state.test.ts).
import { createStore, reconcile } from 'solid-js/store';
import type {
  CompileOutputEvent, CompileProgressEvent, CompileResult, CompileStartedEvent, CompileTrigger, DiagnosticCounts,
  PackageInstallEvent, PdfDocumentRef, Recipe,
} from '../ipc/types';

export type CompileUiPhase = 'idle' | 'requested' | 'running' | 'success' | 'failure' | 'cancelled' | 'stalled' | 'spawnError';

export interface CompileUi {
  phase: CompileUiPhase;
  /** Job en cours (après compile://started) */
  running: CompileStartedEvent | null;
  /** Demande optimiste avant compile://started (retour visuel < 50 ms) */
  requestedAtMs: number | null;
  requestedTrigger: CompileTrigger | null;
  queued: boolean;
  waitingQuiet: boolean;
  progress: CompileProgressEvent | null;
  installing: string | null;
  last: CompileResult | null;
  lastSuccessPdf: PdfDocumentRef | null;
  lastSuccessAtMs: number | null;
  counts: DiagnosticCounts;
  /** Sortie en direct du job courant (Journal) */
  liveLog: string;
  recipes: Recipe[];
  /** Annonce lecteur d'écran (CMP-17) */
  announcement: string;
}

export const initialCompile = (): CompileUi => ({
  phase: 'idle', running: null, requestedAtMs: null, requestedTrigger: null, queued: false, waitingQuiet: false,
  progress: null, installing: null, last: null, lastSuccessPdf: null, lastSuccessAtMs: null,
  counts: { errors: 0, warnings: 0, badBoxes: 0, infos: 0 }, liveLog: '', recipes: [], announcement: '',
});

export type CompileEvent =
  | { type: 'request'; trigger: CompileTrigger; atMs: number }
  | { type: 'ack'; state: 'started' | 'queued' | 'waitingQuiet' }
  | { type: 'requestFailed' }
  | { type: 'started'; ev: CompileStartedEvent }
  | { type: 'progress'; ev: CompileProgressEvent }
  | { type: 'output'; ev: CompileOutputEvent }
  | { type: 'package'; ev: PackageInstallEvent }
  | { type: 'finished'; ev: CompileResult };

const LIVE_LOG_MAX = 2_000_000;

export function announce(r: CompileResult): string {
  const s = (r.durationMs / 1000).toLocaleString('fr-FR', { maximumFractionDigits: 1, minimumFractionDigits: 1 });
  const w = r.counts.warnings;
  const e = r.counts.errors;
  switch (r.status) {
    case 'success':
      return `Compilation réussie en ${s} seconde${r.durationMs >= 2000 ? 's' : ''}` + (w ? `, ${w} avertissement${w > 1 ? 's' : ''}` : '');
    case 'failure':
      return `Échec de la compilation, ${e} erreur${e > 1 ? 's' : ''}`;
    case 'cancelled':
      return 'Compilation annulée';
    case 'stalled':
      return 'Compilation bloquée, arrêtée';
    default:
      return "Échec du lancement de la compilation";
  }
}

export function reduceCompile(s: CompileUi, e: CompileEvent): CompileUi {
  switch (e.type) {
    case 'request':
      return { ...s, phase: s.running ? 'running' : 'requested', requestedAtMs: e.atMs, requestedTrigger: e.trigger };
    case 'ack':
      return { ...s, queued: e.state === 'queued', waitingQuiet: e.state === 'waitingQuiet' };
    case 'requestFailed':
      return { ...s, phase: s.running ? 'running' : s.last ? (s.last.status as CompileUiPhase) : 'idle', requestedAtMs: null, requestedTrigger: null };
    case 'started':
      return {
        ...s, phase: 'running', running: e.ev, requestedAtMs: null, requestedTrigger: null, queued: false,
        waitingQuiet: false, progress: null, installing: null, liveLog: '',
      };
    case 'progress':
      if (s.running && e.ev.jobId !== s.running.jobId) return s;
      return { ...s, progress: e.ev, installing: e.ev.installingPackage ?? s.installing };
    case 'output': {
      if (s.running && e.ev.jobId !== s.running.jobId) return s;
      const log = s.liveLog + e.ev.chunk;
      return { ...s, liveLog: log.length > LIVE_LOG_MAX ? log.slice(-LIVE_LOG_MAX) : log };
    }
    case 'package':
      return { ...s, installing: e.ev.state === 'installing' ? e.ev.package : null };
    case 'finished': {
      const r = e.ev;
      const stillRunning = s.running && s.running.jobId !== r.jobId ? s.running : null;
      const success = r.pdf && (r.status === 'success' || r.status === 'failure');
      const next: CompileUi = {
        ...s,
        running: stillRunning,
        phase: stillRunning || s.requestedAtMs ? 'running' : (r.status as CompileUiPhase),
        last: r,
        counts: r.status === 'cancelled' ? s.counts : r.counts,
        progress: stillRunning ? s.progress : null,
        installing: null,
        lastSuccessPdf: success ? r.pdf : s.lastSuccessPdf,
        lastSuccessAtMs: success && r.status === 'success' ? r.finishedAtMs : success ? r.finishedAtMs : s.lastSuccessAtMs,
        announcement: announce(r),
      };
      return next;
    }
  }
}

const [compile, setCompileStore] = createStore<CompileUi>(initialCompile());
export { compile };

export function dispatchCompile(e: CompileEvent): void {
  setCompileStore(reconcile(reduceCompile(compile, e), { merge: true }));
}
export function setRecipes(r: Recipe[]): void {
  setCompileStore('recipes', r);
}
export function hydrateCompile(last: CompileResult | null, running: CompileStartedEvent | null, lastSuccessPdf: PdfDocumentRef | null): void {
  setCompileStore({
    last, running, lastSuccessPdf, phase: running ? 'running' : last ? (last.status as CompileUiPhase) : 'idle',
    counts: last?.counts ?? { errors: 0, warnings: 0, badBoxes: 0, infos: 0 },
    lastSuccessAtMs: lastSuccessPdf?.mtimeMs ?? null,
  });
}
export const isCompiling = () => compile.phase === 'running' || compile.phase === 'requested';
export const resetCompile = () => setCompileStore(reconcile(initialCompile()));
