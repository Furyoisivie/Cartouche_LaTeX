// SPDX-License-Identifier: GPL-3.0-or-later
// Diff unique pour toutes les sources (3.7) : assistant (MVP), puis MCP, pont IDE Claude Code et FIM (v1).
// propose() applique la proposition dans le tampon (un seul événement d'historique) et affiche le diff contre
// l'original ; l'utilisateur accepte ou rejette par bloc ou en totalité. Tout accepter laisse le texte
// proposé en place : un seul Ctrl+Z annule l'ensemble.
import { acceptChunk, getChunks, getOriginalDoc, goToNextChunk, goToPreviousChunk, rejectChunk } from '@codemirror/merge';
import { undo, undoDepth } from '@codemirror/commands';
import { EditorSelection, Transaction, type ChangeSpec } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { diffSlot } from '../cm/extensionSlots';
import { diffExtension } from './inlineDiff';

export type DiffOrigin = 'assistant' | 'mcp' | 'claudeIde' | 'fim';
export type DiffDecision = 'accepted' | 'rejected' | 'partial';

/** Modification en positions du document à la version `baseVersion` */
export interface TextEdit { from: number; to: number; insert: string; }

export interface DiffProposal {
  origin: DiffOrigin;
  rel: string;
  edits: TextEdit[];
  baseVersion: number;
  /** Libellé de la barre de bloc ("Proposé par qwen3.5:9b") */
  label?: string;
}

interface Session {
  view: EditorView;
  proposal: DiffProposal;
  resolve: (d: DiffDecision) => void;
  accepted: number;
  rejected: number;
  total: number;
  undoDepthAfter: number;
  docAfter: string;
  onChange: () => void;
}

const sessions = new Map<EditorView, Session>();
type Listener = (rel: string, active: boolean, chunks: number) => void;
const listeners = new Set<Listener>();
export function onDiffStateChange(l: Listener): () => void {
  listeners.add(l);
  return () => listeners.delete(l);
}
const notifyAll = (s: Session, active: boolean) => {
  const n = active ? (getChunks(s.view.state)?.chunks.length ?? 0) : 0;
  listeners.forEach((l) => l(s.proposal.rel, active, n));
};

export function hasDiff(view: EditorView | null): boolean {
  return !!view && sessions.has(view);
}

/** Ouvre une proposition dans la vue donnée (qui affiche `proposal.rel`). */
export function propose(view: EditorView, proposal: DiffProposal): Promise<DiffDecision> {
  const existing = sessions.get(view);
  if (existing) finish(existing, 'reject');
  const original = view.state.doc.toString();
  const changes: ChangeSpec[] = [...proposal.edits].sort((a, b) => a.from - b.from).map((e) => ({ from: e.from, to: e.to, insert: e.insert }));
  return new Promise<DiffDecision>((resolve) => {
    view.dispatch({
      changes,
      annotations: [Transaction.userEvent.of('input.diff')],
      effects: diffSlot.reconfigure(diffExtension(original, proposal.label ?? 'Proposition')),
      selection: changes.length ? EditorSelection.cursor((changes[0] as { from: number }).from) : undefined,
      scrollIntoView: true,
    });
    const total = getChunks(view.state)?.chunks.length ?? 0;
    const s: Session = {
      view, proposal, resolve, accepted: 0, rejected: 0, total,
      undoDepthAfter: undoDepth(view.state), docAfter: view.state.doc.toString(), onChange: () => {},
    };
    sessions.set(view, s);
    if (total === 0) {
      finish(s, 'accept');
      return;
    }
    notifyAll(s, true);
  });
}

/** Après un accept/reject de bloc : termine la session quand il n'y a plus de bloc. */
function afterChunkAction(s: Session): void {
  const left = getChunks(s.view.state)?.chunks.length ?? 0;
  if (left === 0) {
    const decision: DiffDecision = s.rejected === 0 ? 'accepted' : s.accepted === 0 ? 'rejected' : 'partial';
    close(s, decision);
  } else notifyAll(s, true);
}

function close(s: Session, d: DiffDecision): void {
  sessions.delete(s.view);
  s.view.dispatch({ effects: diffSlot.reconfigure([]) });
  notifyAll(s, false);
  s.resolve(d);
}

function finish(s: Session, mode: 'accept' | 'reject'): void {
  const view = s.view;
  if (mode === 'accept') {
    const d: DiffDecision = s.rejected === 0 ? 'accepted' : 'partial';
    close(s, d);
    return;
  }
  // Tout rejeter : si rien n'a bougé depuis la proposition, on la retire de l'historique par undo.
  const untouched = view.state.doc.toString() === s.docAfter && undoDepth(view.state) === s.undoDepthAfter;
  if (untouched) {
    view.dispatch({ effects: diffSlot.reconfigure([]) });
    undo(view);
  } else {
    const chunks = getChunks(view.state)?.chunks ?? [];
    const orig = getOriginalDoc(view.state);
    const changes = chunks.map((c) => ({ from: c.fromB, to: Math.min(c.toB, view.state.doc.length), insert: orig.sliceString(c.fromA, Math.min(c.toA, orig.length)) }));
    view.dispatch({ changes, annotations: Transaction.userEvent.of('delete.diff') });
  }
  sessions.delete(s.view);
  view.dispatch({ effects: diffSlot.reconfigure([]) });
  notifyAll(s, false);
  s.resolve(s.accepted > 0 ? 'partial' : 'rejected');
}

// ---- Commandes (portée `diff`)
function sessionOf(view: EditorView | null): Session | null {
  return view ? (sessions.get(view) ?? null) : null;
}
export function acceptHunk(view: EditorView | null): boolean {
  const s = sessionOf(view);
  if (!s) return false;
  if (acceptChunk(s.view)) s.accepted++;
  else {
    goToNextChunk(s.view);
    if (acceptChunk(s.view)) s.accepted++;
  }
  afterChunkAction(s);
  return true;
}
export function rejectHunk(view: EditorView | null): boolean {
  const s = sessionOf(view);
  if (!s) return false;
  if (rejectChunk(s.view)) s.rejected++;
  else {
    goToNextChunk(s.view);
    if (rejectChunk(s.view)) s.rejected++;
  }
  afterChunkAction(s);
  return true;
}
export function acceptAll(view: EditorView | null): boolean {
  const s = sessionOf(view);
  if (!s) return false;
  finish(s, 'accept');
  return true;
}
export function rejectAll(view: EditorView | null): boolean {
  const s = sessionOf(view);
  if (!s) return false;
  finish(s, 'reject');
  return true;
}
export function nextHunk(view: EditorView | null): boolean {
  return !!sessionOf(view) && goToNextChunk(view!);
}
export function prevHunk(view: EditorView | null): boolean {
  return !!sessionOf(view) && goToPreviousChunk(view!);
}
export function remainingChunks(view: EditorView | null): number {
  return view && sessions.has(view) ? (getChunks(view.state)?.chunks.length ?? 0) : 0;
}

/** Convertit des modifications par lignes (1-based, incluses) en positions. */
export function lineEdits(doc: { line(n: number): { from: number; to: number }; lines: number; length: number }, edits: { startLine: number; endLine: number; replacement: string }[]): TextEdit[] {
  return edits.map((e) => {
    const a = doc.line(Math.max(1, Math.min(e.startLine, doc.lines)));
    const b = doc.line(Math.max(1, Math.min(e.endLine, doc.lines)));
    return { from: a.from, to: b.to, insert: e.replacement.replace(/\n$/, '') };
  });
}
