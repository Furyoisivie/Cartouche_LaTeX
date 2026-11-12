// SPDX-License-Identifier: GPL-3.0-or-later
// Construction du contexte envoyé au modèle (AI-08, AI-09). Pur : testé sans vue ni IPC.
import type { ContextChip, Diagnostic, KbSearchHit } from '../ipc/types';

export interface ContextInput {
  activeRel: string | null;
  activeText: string | null;
  /** Ligne du curseur (1-based), pour centrer la troncature */
  cursorLine: number;
  selection: { rel: string; fromLine: number; toLine: number; text: string } | null;
  errors: Diagnostic[];
  /** Texte des fichiers concernés par les erreurs (pour les lignes autour) */
  fileText: (rel: string) => string | null;
  rootRel: string | null;
  rootText: string | null;
  extraFiles: { rel: string; text: string }[];
  errorContextLines: number;
}

export interface ChipToggles { file: boolean; selection: boolean; errors: boolean; preamble: boolean; kb: boolean; }

export interface ContextPart {
  chip: ContextChip;
  /** Texte exact envoyé (aperçu au clic sur l'étiquette) */
  text: string;
  truncatedNote: string | null;
}

export const estimateTokens = (chars: number) => Math.ceil(chars / 3.5);

export function preambleOf(rootText: string | null): string | null {
  if (!rootText) return null;
  const i = rootText.indexOf('\\begin{document}');
  return i >= 0 ? rootText.slice(0, i).trimEnd() : null;
}

/** Fenêtre de lignes centrée sur le curseur, pour tenir dans `maxChars`. */
export function truncateAround(text: string, cursorLine: number, maxChars: number): { text: string; from: number; to: number; total: number } {
  const lines = text.split('\n');
  const total = lines.length;
  if (text.length <= maxChars) return { text, from: 1, to: total, total };
  let lo = Math.max(0, cursorLine - 1);
  let hi = lo;
  let size = lines[lo]?.length ?? 0;
  while (size < maxChars && (lo > 0 || hi < total - 1)) {
    if (hi < total - 1) { hi++; size += lines[hi].length + 1; }
    if (size >= maxChars) break;
    if (lo > 0) { lo--; size += lines[lo].length + 1; }
  }
  return { text: lines.slice(lo, hi + 1).join('\n'), from: lo + 1, to: hi + 1, total };
}

export function errorsBlock(errors: Diagnostic[], fileText: (rel: string) => string | null, around: number): string {
  return errors
    .map((d) => {
      const loc = d.file?.rel ? `${d.file.rel}:${d.line ?? '?'}` : 'journal';
      let ctx = '';
      if (d.file?.rel && d.line) {
        const t = fileText(d.file.rel);
        if (t) {
          const lines = t.split('\n');
          const a = Math.max(1, d.line - around);
          const b = Math.min(lines.length, d.line + around);
          ctx = lines.slice(a - 1, b).map((l, i) => `${String(a + i).padStart(4)}${a + i === d.line ? ' >' : '  '} ${l}`).join('\n');
        }
      }
      return `<erreur emplacement="${loc}">\n${d.message}\n${d.raw.split('\n').slice(0, 3).join('\n')}${ctx ? `\n<lignes>\n${ctx}\n</lignes>` : ''}\n</erreur>`;
    })
    .join('\n');
}

/** Construit les parties de contexte actives, en tronquant le fichier courant si le budget est dépassé. */
export function buildContext(input: ContextInput, toggles: ChipToggles, numCtx: number, promptChars: number): { parts: ContextPart[]; tokens: number } {
  const parts: ContextPart[] = [];
  if (toggles.selection && input.selection) {
    const s = input.selection;
    parts.push({
      chip: { kind: 'selection', label: `Sélection l.${s.fromLine} à ${s.toLine}`, rel: s.rel, fromLine: s.fromLine, toLine: s.toLine, chars: s.text.length },
      text: `<selection fichier="${s.rel}" lignes="${s.fromLine}-${s.toLine}">\n${s.text}\n</selection>`,
      truncatedNote: null,
    });
  }
  if (toggles.errors && input.errors.length) {
    const t = errorsBlock(input.errors, input.fileText, input.errorContextLines);
    const first = input.errors[0];
    const label = input.errors.length === 1 && first.line ? `Erreur l.${first.line}` : `Erreurs (${input.errors.length})`;
    parts.push({ chip: { kind: 'errors', label, rel: first.file?.rel ?? null, fromLine: first.line, toLine: first.line, chars: t.length }, text: t, truncatedNote: null });
  }
  if (toggles.preamble) {
    const pre = preambleOf(input.rootText);
    if (pre && input.rootRel) {
      parts.push({
        chip: { kind: 'preamble', label: 'Préambule', rel: input.rootRel, fromLine: 1, toLine: pre.split('\n').length, chars: pre.length },
        text: `<preambule fichier="${input.rootRel}">\n${pre}\n</preambule>`,
        truncatedNote: null,
      });
    }
  }
  for (const f of input.extraFiles) {
    parts.push({
      chip: { kind: 'extraFile', label: f.rel.split('/').pop() ?? f.rel, rel: f.rel, fromLine: null, toLine: null, chars: f.text.length },
      text: `<fichier chemin="${f.rel}">\n${f.text}\n</fichier>`,
      truncatedNote: null,
    });
  }
  const fixedChars = parts.reduce((n, p) => n + p.text.length, 0) + promptChars + 1600; // 1600 : prompt système
  if (toggles.file && input.activeRel && input.activeText !== null) {
    const budgetChars = Math.floor(numCtx * 3.5) - fixedChars - 2000; // 2000 : place pour la réponse
    const tr = truncateAround(input.activeText, input.cursorLine, Math.max(2000, budgetChars));
    const truncated = tr.to - tr.from + 1 < tr.total;
    const note = truncated ? `tronqué, ${(tr.to - tr.from + 1).toLocaleString('fr-FR')} lignes sur ${tr.total.toLocaleString('fr-FR')}` : null;
    parts.unshift({
      chip: { kind: 'file', label: input.activeRel.split('/').pop() ?? input.activeRel, rel: input.activeRel, fromLine: tr.from, toLine: tr.to, chars: tr.text.length },
      text: `<fichier chemin="${input.activeRel}"${truncated ? ` lignes="${tr.from}-${tr.to}"` : ''}>\n${tr.text}\n</fichier>`,
      truncatedNote: note,
    });
  }
  const tokens = estimateTokens(parts.reduce((n, p) => n + p.text.length, 0) + promptChars + 1600);
  return { parts, tokens };
}

/** Extrait les mentions @fichier, @sélection, @erreurs, @préambule d'un message. */
export function parseMentions(text: string, files: string[]): { selection: boolean; errors: boolean; preamble: boolean; files: string[] } {
  const r = { selection: false, errors: false, preamble: false, files: [] as string[] };
  for (const m of text.matchAll(/@([\p{L}\w./-]+)/gu)) {
    const w = m[1].toLowerCase();
    if (w === 'sélection' || w === 'selection') r.selection = true;
    else if (w === 'erreurs' || w === 'erreur') r.errors = true;
    else if (w === 'préambule' || w === 'preambule') r.preamble = true;
    else {
      const f = files.find((x) => x === m[1] || x.split('/').pop() === m[1]);
      if (f) r.files.push(f);
    }
  }
  return r;
}

// ---- Registre des fournisseurs de contexte (point d'extension v1 : base de connaissances)
export type ContextProvider = () => Promise<ContextPart | null>;
const providers = new Map<ContextChip['kind'], ContextProvider>();
export function registerContextProvider(kind: ContextChip['kind'], provider: ContextProvider): void {
  providers.set(kind, provider);
}
export const contextProvider = (kind: ContextChip['kind']) => providers.get(kind);

/**
 * Formate des résultats de `kb_search` en un unique ContextPart injectable dans le
 * prompt. Null si la liste est vide pour éviter d'émettre un bloc vide bavard.
 *
 * Chaque hit est enveloppé dans <kb source="…"> : la balise `source` est descriptive
 * pour que le modèle puisse citer, et l'enveloppe isole clairement le contenu
 * documentaire des instructions système (cf. SYSTEM_PROMPT).
 */
export function buildKbPart(hits: KbSearchHit[]): ContextPart | null {
  if (!hits.length) return null;
  const blocks = hits
    .map((h) => {
      const title = h.title ? ` title="${h.title.replace(/"/g, '&quot;')}"` : '';
      return `<kb source="${h.sourcePath}" kind="${h.sourceKind}"${title}>\n${h.snippet}\n</kb>`;
    })
    .join('\n');
  const chars = blocks.length;
  return {
    chip: { kind: 'kb', label: `Base de connaissances (${hits.length})`, rel: null, fromLine: null, toLine: null, chars },
    text: blocks,
    truncatedNote: null,
  };
}
