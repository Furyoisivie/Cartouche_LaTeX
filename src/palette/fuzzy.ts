// SPDX-License-Identifier: GPL-3.0-or-later
// Correspondance floue type fzf (PAL-01, PAL-02) : sous-séquence, bonus de début de mot, de séparateur et de
// lettres consécutives, pénalité de longueur. Renvoie les positions pour la mise en gras des lettres.
// Objectif : 20 000 entrées en moins de 16 ms par frappe (préfiltre rapide sur la sous-séquence).

export interface FuzzyResult { score: number; positions: number[]; }

const SEP = new Set(['/', '\\', ' ', '_', '-', '.', ':', '(', ')']);

export function fuzzyMatch(query: string, target: string): FuzzyResult | null {
  if (!query) return { score: 0, positions: [] };
  const q = query.toLowerCase();
  const t = target.toLowerCase();
  // Préfiltre : sous-séquence
  let qi = 0;
  for (let i = 0; i < t.length && qi < q.length; i++) if (t[i] === q[qi]) qi++;
  if (qi < q.length) return null;
  // Meilleur alignement glouton depuis chaque départ possible de la première lettre (borné)
  let best: FuzzyResult | null = null;
  let starts = 0;
  for (let s = t.indexOf(q[0]); s >= 0 && starts < 8; s = t.indexOf(q[0], s + 1), starts++) {
    const pos: number[] = [];
    let score = 0;
    let j = s;
    let prev = -2;
    let ok = true;
    for (let k = 0; k < q.length; k++) {
      while (j < t.length && t[j] !== q[k]) j++;
      if (j >= t.length) { ok = false; break; }
      pos.push(j);
      let sc = 1;
      if (j === 0 || SEP.has(target[j - 1])) sc += 8;
      else if (target[j] !== t[j] && target[j - 1] === t[j - 1]) sc += 6; // camelCase
      if (j === prev + 1) sc += 5;
      if (target[j] === query[k]) sc += 0.5;
      score += sc;
      prev = j;
      j++;
    }
    if (!ok) continue;
    score -= (pos[pos.length - 1] - pos[0] - q.length + 1) * 0.3;
    score -= t.length * 0.02;
    // Bonus si la correspondance est dans le nom de fichier (après le dernier /)
    const slash = Math.max(target.lastIndexOf('/'), target.lastIndexOf('\\'));
    if (pos[0] > slash) score += 4;
    if (!best || score > best.score) best = { score, positions: pos };
  }
  return best;
}

export interface Ranked<T> { item: T; score: number; positions: number[]; }

export function fuzzyRank<T>(query: string, items: readonly T[], key: (t: T) => string, boost?: (t: T) => number, limit = 200): Ranked<T>[] {
  const out: Ranked<T>[] = [];
  for (const it of items) {
    const r = fuzzyMatch(query, key(it));
    if (r) out.push({ item: it, score: r.score + (boost?.(it) ?? 0), positions: r.positions });
  }
  out.sort((a, b) => b.score - a.score);
  return out.length > limit ? out.slice(0, limit) : out;
}
