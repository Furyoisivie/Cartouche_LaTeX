// SPDX-License-Identifier: GPL-3.0-or-later
// Panneau Problèmes (LOG-08) : diagnostics de la dernière compilation, filtres, sélection, navigation F4.
import { createStore } from 'solid-js/store';
import type { Diagnostic, Severity } from '../ipc/types';

export interface ProblemsState {
  list: Diagnostic[];
  filters: Record<'error' | 'warning' | 'badbox', boolean>;
  text: string;
  selectedId: string | null;
  collapsed: Record<string, boolean>;
}

const [problems, setProblems] = createStore<ProblemsState>({
  list: [],
  filters: { error: true, warning: true, badbox: true },
  text: '',
  selectedId: null,
  collapsed: {},
});
export { problems, setProblems };

export const groupKey = (d: Diagnostic) => d.file?.rel ?? d.file?.abs ?? '(journal)';

export function filterKey(s: Severity): 'error' | 'warning' | 'badbox' {
  return s === 'error' ? 'error' : s === 'warning' ? 'warning' : 'badbox';
}

/** Liste triée par fichier puis ligne, filtrée. */
export function visibleProblems(p: ProblemsState = problems, ignored: Set<string> = new Set()): Diagnostic[] {
  const t = p.text.trim().toLowerCase();
  return p.list
    .filter((d) => p.filters[filterKey(d.severity)])
    .filter((d) => !ignored.has(`${d.code}|${d.message.replace(/\d+/g, '#').trim()}`) || d.severity === 'error')
    .filter((d) => !t || d.message.toLowerCase().includes(t) || groupKey(d).toLowerCase().includes(t))
    .sort((a, b) => groupKey(a).localeCompare(groupKey(b)) || (a.line ?? 0) - (b.line ?? 0));
}

export function setDiagnosticsList(list: Diagnostic[]): void {
  setProblems({ list, selectedId: null });
}

/** Suivant/précédent dans une liste, en partant d'une position (rel, line) ou de la sélection. */
export function stepProblem(
  list: Diagnostic[], dir: 1 | -1, from: { rel: string | null; line: number } | null, selectedId: string | null,
  only?: Severity,
): Diagnostic | null {
  const l = only ? list.filter((d) => d.severity === only) : list;
  if (!l.length) return null;
  const si = selectedId ? l.findIndex((d) => d.id === selectedId) : -1;
  if (si >= 0) return l[(si + dir + l.length) % l.length];
  if (from && from.rel) {
    const key = (d: Diagnostic) => [groupKey(d), d.line ?? 0] as const;
    const cmp = (d: Diagnostic) => {
      const [g, ln] = key(d);
      const c = g.localeCompare(from.rel!);
      return c !== 0 ? c : ln - from.line;
    };
    if (dir === 1) return l.find((d) => cmp(d) > 0) ?? l[0];
    for (let i = l.length - 1; i >= 0; i--) if (cmp(l[i]) < 0) return l[i];
    return l[l.length - 1];
  }
  return dir === 1 ? l[0] : l[l.length - 1];
}

export function byFile(list: Diagnostic[]): Record<string, Diagnostic[]> {
  const out: Record<string, Diagnostic[]> = {};
  for (const d of list) {
    if (!d.file?.rel) continue;
    (out[d.file.rel] ??= []).push(d);
  }
  return out;
}
