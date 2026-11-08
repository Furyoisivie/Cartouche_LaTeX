// SPDX-License-Identifier: GPL-3.0-or-later
// Modèle de tampon (rel, version, hash disque connu, encodage, fin de ligne, état disque).
// Logique pure (sans Solid ni vue) : décisions sur les modifications externes et les conflits (FS-08 à FS-10).
import type { Eol, FileContent, TextEncoding } from '../ipc/types';

export type DiskState = 'ok' | 'changed' | 'conflict' | 'deleted';

export interface BufferMeta {
  rel: string;
  /** Hash du contenu disque connu (écriture conditionnelle FS-05) */
  hash: string | null;
  mtimeMs: number;
  encoding: TextEncoding;
  eol: Eol;
  mixedEol: boolean;
  readOnly: boolean;
  dirty: boolean;
  /** Version du document (incrémentée à chaque modification) */
  version: number;
  disk: DiskState;
  /** Enregistrement automatique suspendu (conflit non résolu, diff en cours) */
  autoSaveSuspended: boolean;
  banner: BufferBanner | null;
  /** Dernière écriture externe : auteur présumé et heure */
  agent: { by: string; atMs: number } | null;
  /** Diff proposé en cours (DiffController) */
  diff: { origin: string; label: string; chunks: number } | null;
  /** Fusion disque / tampon en cours */
  merging: boolean;
}

export type BufferBanner =
  | { kind: 'reloaded'; by: string }
  | { kind: 'conflict' }
  | { kind: 'deleted' }
  | { kind: 'encoding'; message: string; line: number | null }
  | { kind: 'readOnly' };

export function metaFromContent(fc: FileContent): BufferMeta {
  return {
    rel: fc.rel, hash: fc.hash, mtimeMs: fc.mtimeMs, encoding: fc.encoding, eol: fc.eol, mixedEol: fc.mixedEol,
    readOnly: fc.readOnly, dirty: false, version: 0, disk: 'ok', autoSaveSuspended: false,
    banner: fc.readOnly ? { kind: 'readOnly' } : null, agent: null, diff: null, merging: false,
  };
}

export type ExternalAction =
  | { action: 'ignore' }
  | { action: 'reload' }
  | { action: 'conflict' }
  | { action: 'deleted' };

/** Que faire d'une modification disque externe d'un fichier ouvert ? */
export function decideExternal(meta: Pick<BufferMeta, 'hash' | 'dirty'>, change: { kind: string; hash: string | null }): ExternalAction {
  if (change.kind === 'removed') return { action: 'deleted' };
  if (change.hash && change.hash === meta.hash) return { action: 'ignore' };
  return meta.dirty ? { action: 'conflict' } : { action: 'reload' };
}

/** Changement minimal (préfixe et suffixe communs) pour recharger sans perdre curseur ni défilement. */
export function minimalChange(oldText: string, newText: string): { from: number; to: number; insert: string } | null {
  if (oldText === newText) return null;
  let start = 0;
  const max = Math.min(oldText.length, newText.length);
  while (start < max && oldText.charCodeAt(start) === newText.charCodeAt(start)) start++;
  let endOld = oldText.length;
  let endNew = newText.length;
  while (endOld > start && endNew > start && oldText.charCodeAt(endOld - 1) === newText.charCodeAt(endNew - 1)) {
    endOld--;
    endNew--;
  }
  return { from: start, to: endOld, insert: newText.slice(start, endNew) };
}

/** Nom présumé de l'auteur d'une écriture externe : le terminal actif s'il exécute un agent. */
export function guessAgent(activeTerminalProfile: string | null): string {
  if (activeTerminalProfile === 'claude') return 'claude';
  if (activeTerminalProfile === 'codex') return 'codex';
  return 'un autre processus';
}
