// SPDX-License-Identifier: GPL-3.0-or-later
// IA : ouvrir l'assistant, construire le contexte, Expliquer et Corriger avec l'IA (AI-08, AI-13, AI-14),
// application des blocs de code (Insérer, Remplacer la sélection, Appliquer en diff : AI-12).
import { EditorSelection } from '@codemirror/state';
import type { Diagnostic } from '../ipc/types';
import { registerCommands } from '../palette/commandRegistry';
import { ai, currentModel, isOnline, newConversation, send, stop, type Turn } from '../state/assistant';
import {
  activeRel, activeView, bufferText, cursor, editors, openFile, viewFor, setMeta,
} from '../state/editors';
import { problems } from '../state/diagnostics';
import { notify, statusMessage } from '../state/notifications';
import { rootRel } from '../state/project';
import { S } from '../state/settings';
import { assistantShown, revealAssistant, setLayout, showBottom } from '../state/layout';
import { buildContext, type ChipToggles, type ContextInput } from '../assistant/context';
import { FIX_SCHEMA, explainPrompt, fixPrompt } from '../assistant/prompts';
import { lineEdits, propose, type DiffDecision } from '../editor/diff/DiffController';
import { basename } from '../util/text';
import { compile } from './compile';

/** Dernier éditeur actif (cible d'Insérer quand le focus est dans l'assistant). */
let lastEditor: { rel: string } | null = null;
export function noteActiveEditor(rel: string | null): void {
  if (rel) lastEditor = { rel };
}

export function currentSelection(): ContextInput['selection'] {
  const v = activeView();
  const rel = activeRel();
  if (!v || !rel) return null;
  const s = v.state.selection.main;
  if (s.empty) return null;
  const a = v.state.doc.lineAt(s.from);
  const b = v.state.doc.lineAt(s.to);
  return { rel, fromLine: a.number, toLine: b.number, text: v.state.sliceDoc(s.from, s.to) };
}

export function contextInput(extraFiles: { rel: string; text: string }[] = [], errors?: Diagnostic[]): ContextInput {
  const rel = activeRel() ?? lastEditor?.rel ?? null;
  const root = rootRel();
  return {
    activeRel: rel,
    activeText: rel ? bufferText(rel) : null,
    cursorLine: cursor().line,
    selection: currentSelection(),
    errors: errors ?? problems.list.filter((d) => d.severity === 'error'),
    fileText: (r) => bufferText(r),
    rootRel: root,
    rootText: root ? bufferText(root) : null,
    extraFiles,
    errorContextLines: S('ai.errorContextLines'),
  };
}

/** Ctrl+Alt+I : ouvre l'assistant, focus dans la saisie ; une sélection devient l'étiquette "Sélection". */
export function openAssistant(): void {
  revealAssistant();
  requestAnimationFrame(() => document.querySelector<HTMLTextAreaElement>('#chat-input')?.focus());
}

// ---- Expliquer (AI-13)
export async function explain(d: Diagnostic): Promise<void> {
  if (!S('ai.enabled')) return void notify('info', "L'IA locale est désactivée (Réglages > IA locale).");
  if (!isOnline()) return void notify('warning', `Ollama ne répond pas sur ${S('ai.ollamaHost').replace(/^https?:\/\//, '')}.`);
  const input = contextInput([], [d]);
  const toggles: ChipToggles = { file: false, selection: false, errors: true, preamble: true, kb: false };
  const prompt = explainPrompt(d);
  const ctx = buildContext(input, toggles, S('ai.numCtx'), prompt.length);
  const toOutput = !assistantShown();
  if (toOutput) showBottom('ai');
  await send({
    text: prompt, parts: ctx.parts, chips: ctx.parts.map((p) => p.chip), target: null, ctxTokens: ctx.tokens,
    toOutput: toOutput ? { title: `Expliquer : ${d.message.slice(0, 60)}` } : undefined,
  });
}

// ---- Corriger avec l'IA (AI-14)
interface FixReply { explanation: string; edits: { file: string; startLine: number; endLine: number; replacement: string }[]; packagesRequired: string[]; }

export function validateFix(raw: string, knownFile: (rel: string) => number | null): { ok: true; fix: FixReply } | { ok: false; error: string } {
  let j: unknown;
  try {
    j = JSON.parse(raw.trim().replace(/^```(?:json)?\s*|\s*```$/g, ''));
  } catch {
    return { ok: false, error: "La réponse du modèle n'est pas un JSON valide." };
  }
  const f = j as FixReply;
  if (!f || typeof f.explanation !== 'string' || !Array.isArray(f.edits) || !Array.isArray(f.packagesRequired ?? [])) {
    return { ok: false, error: 'La réponse ne respecte pas le schéma attendu (explanation, edits, packagesRequired).' };
  }
  for (const e of f.edits) {
    const lines = knownFile(e.file);
    if (lines === null) return { ok: false, error: `Fichier inconnu dans la réponse : ${e.file}` };
    if (!Number.isInteger(e.startLine) || !Number.isInteger(e.endLine) || e.startLine < 1 || e.endLine < e.startLine || e.endLine > lines) {
      return { ok: false, error: `Plage invalide pour ${e.file} : lignes ${e.startLine} à ${e.endLine}.` };
    }
  }
  return { ok: true, fix: { ...f, packagesRequired: f.packagesRequired ?? [] } };
}

export async function fixWithAi(d: Diagnostic): Promise<void> {
  if (!S('ai.enabled')) return void notify('info', "L'IA locale est désactivée (Réglages > IA locale).");
  if (!isOnline()) return void notify('warning', `Ollama ne répond pas sur ${S('ai.ollamaHost').replace(/^https?:\/\//, '')}.`);
  const input = contextInput([], [d]);
  const toggles: ChipToggles = { file: true, selection: false, errors: true, preamble: true, kb: false };
  const prompt = fixPrompt(d);
  const ctx = buildContext(input, toggles, S('ai.numCtx'), prompt.length);
  const toOutput = !assistantShown();
  if (toOutput) showBottom('ai');
  const r = await send({
    text: prompt, parts: ctx.parts, chips: ctx.parts.map((p) => p.chip), target: null, ctxTokens: ctx.tokens,
    format: FIX_SCHEMA, fix: true, toOutput: toOutput ? { title: `Corriger : ${d.message.slice(0, 60)}` } : undefined,
  });
  if (!r.ok) return;
  const v = validateFix(r.text, (rel) => {
    const t = bufferText(rel);
    if (t !== null) return t.split('\n').length;
    return editors.meta[rel] ? 1e9 : null;
  });
  if (!v.ok) {
    notify('warning', v.error, { detail: r.text.slice(0, 400) });
    return;
  }
  const fix = v.fix;
  if (!fix.edits.length && !fix.packagesRequired.length) {
    statusMessage("L'IA n'a proposé aucune modification.");
    return;
  }
  // Un diff par fichier ; d'abord celui de l'erreur
  const byFile = new Map<string, FixReply['edits']>();
  for (const e of fix.edits) byFile.set(e.file, [...(byFile.get(e.file) ?? []), e]);
  // Paquets requis absents du préambule : bloc supplémentaire dans le préambule (AI-14)
  const root = rootRel();
  if (root && fix.packagesRequired.length) {
    const rt = bufferText(root) ?? (await openFile(root, { focus: false }))?.state.doc.toString() ?? '';
    const missing = fix.packagesRequired.filter((p) => !new RegExp(`\\\\usepackage(\\[[^\\]]*\\])?\\{[^}]*\\b${p}\\b`).test(rt));
    if (missing.length) {
      const lines = rt.split('\n');
      const bd = lines.findIndex((l) => l.includes('\\begin{document}'));
      const lastPkg = lines.slice(0, bd < 0 ? lines.length : bd).map((l, i) => (/\\usepackage/.test(l) ? i : -1)).filter((i) => i >= 0).pop() ?? 0;
      const at = lastPkg + 1;
      const add = missing.map((p) => `\\usepackage{${p}}`).join('\n');
      byFile.set(root, [...(byFile.get(root) ?? []), { file: root, startLine: at, endLine: at, replacement: lines[at - 1] + '\n' + add }]);
    }
  }
  let compileAfter = false;
  for (const [rel, edits] of byFile) {
    const view = await openFile(rel, { focus: true });
    if (!view) continue;
    const decision = await proposeEdits(rel, lineEdits(view.state.doc, edits), currentModel() ?? 'IA', fix.explanation);
    compileAfter = compileAfter || decision !== 'rejected';
  }
  if (compileAfter && acceptAndRecompile) {
    acceptAndRecompile = false;
    void compile('build', 'manual');
  }
}
/** "Accepter et recompiler" (planche 1) */
let acceptAndRecompile = false;
export function setAcceptAndRecompile(): void {
  acceptAndRecompile = true;
}

async function proposeEdits(rel: string, edits: import('../editor/diff/DiffController').TextEdit[], model: string, explanation?: string): Promise<DiffDecision> {
  const view = viewFor(rel);
  if (!view) return 'rejected';
  const meta = editors.meta[rel];
  setMeta(rel, 'diff', { origin: 'assistant', label: `Proposé par ${model}`, chunks: edits.length });
  if (explanation) statusMessage(explanation, 8000);
  const d = await propose(view, { origin: 'assistant', rel, edits, baseVersion: meta?.version ?? 0, label: `Proposé par ${model}` });
  setMeta(rel, 'diff', null);
  return d;
}

// ---- Blocs de code (AI-12)
export function insertCode(code: string): void {
  const rel = activeRel() ?? lastEditor?.rel;
  const v = rel ? viewFor(rel) : null;
  if (!v) return void statusMessage("Aucun éditeur où insérer.");
  v.dispatch(v.state.replaceSelection(code));
  v.focus();
}
export function replaceSelection(code: string): void {
  const rel = activeRel() ?? lastEditor?.rel;
  const v = rel ? viewFor(rel) : null;
  if (!v) return;
  const s = v.state.selection.main;
  if (s.empty) return void statusMessage('Aucune sélection à remplacer.');
  v.dispatch({ changes: { from: s.from, to: s.to, insert: code }, selection: EditorSelection.cursor(s.from + code.length) });
  v.focus();
}

/** Appliquer en diff : contre la plage d'origine du tour (si elle n'a pas changé), sinon la sélection courante. */
export async function applyInDiff(code: string, turn: Turn): Promise<void> {
  const t = turn.target;
  const rel = t?.rel ?? activeRel() ?? lastEditor?.rel;
  if (!rel) return void statusMessage("Aucun éditeur où appliquer le diff.");
  const view = await openFile(rel);
  if (!view) return;
  const doc = view.state.doc;
  let from: number;
  let to: number;
  if (t) {
    const a = doc.line(Math.min(t.fromLine, doc.lines));
    const b = doc.line(Math.min(t.toLine, doc.lines));
    const current = doc.sliceString(a.from, b.to);
    if (current.trim() !== t.text.trim() && !current.includes(t.text.trim())) {
      const sel = view.state.selection.main;
      notify('warning', "La sélection d'origine a changé : diff calculé contre la version courante.");
      if (!sel.empty) ({ from, to } = sel);
      else ({ from, to } = { from: a.from, to: b.to });
    } else {
      // Plage exacte de la sélection d'origine si elle est retrouvée
      const i = current.indexOf(t.text);
      from = i >= 0 ? a.from + i : a.from;
      to = i >= 0 ? from + t.text.length : b.to;
    }
  } else {
    const sel = view.state.selection.main;
    if (sel.empty) {
      const l = doc.lineAt(sel.head);
      from = l.from;
      to = l.from;
      code = code.endsWith('\n') ? code : code + '\n';
    } else ({ from, to } = sel);
  }
  await proposeEdits(rel, [{ from, to, insert: code.replace(/\n$/, t ? '' : '\n') }], turn.model ?? 'IA');
}

export function registerAiCommands(): void {
  registerCommands([
    { id: 'ai.open', title: "Ouvrir l'assistant", category: 'IA', run: () => openAssistant() },
    { id: 'ai.newConversation', title: 'Nouvelle conversation', category: 'IA', run: () => { newConversation(); openAssistant(); } },
    { id: 'ai.stop', title: 'Arrêter la génération', category: 'IA', run: () => (ai.requestId ? void stop() : false), disabled: () => (ai.requestId ? null : 'Aucune génération en cours') },
    {
      id: 'ai.explainCurrent', title: "Expliquer l'erreur courante", category: 'IA',
      run: () => { const d = currentDiag(); if (d) void explain(d); },
      disabled: () => (problems.list.length ? null : 'Aucun problème'),
    },
    {
      id: 'ai.fixCurrent', title: "Corriger l'erreur courante avec l'IA", category: 'IA',
      run: () => { const d = currentDiag(); if (d) void fixWithAi(d); },
      disabled: () => (problems.list.some((d) => d.severity === 'error') ? null : 'Aucune erreur'),
    },
    { id: 'ai.continueInAssistant', title: "Continuer dans l'assistant", category: 'IA', run: () => { setLayout('chatHidden', false); openAssistant(); }, hidden: true },
  ]);
}
function currentDiag(): Diagnostic | null {
  const sel = problems.list.find((d) => d.id === problems.selectedId);
  if (sel) return sel;
  const rel = activeRel();
  const line = cursor().line;
  return problems.list.find((d) => d.file?.rel === rel && d.line === line) ?? problems.list.find((d) => d.severity === 'error') ?? problems.list[0] ?? null;
}
void basename;
