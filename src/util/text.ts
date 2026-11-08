// SPDX-License-Identifier: GPL-3.0-or-later
// Mise en forme française : virgule décimale, espaces fines insécables pour les milliers.
const nf1 = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 1, minimumFractionDigits: 1 });
const nf0 = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 0 });
const nf2 = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2, minimumFractionDigits: 2 });

export const fmt1 = (n: number) => nf1.format(n);
export const fmt0 = (n: number) => nf0.format(n);
export const fmt2 = (n: number) => nf2.format(n);

/** "1,8 s" ; sous une seconde : "640 ms". */
export function fmtDuration(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  return `${fmt1(ms / 1000)} s`;
}
/** "5,4 Go", "986 Mo". */
export function fmtBytes(b: number): string {
  if (b >= 1e9) return `${fmt1(b / 1e9)} Go`;
  if (b >= 1e6) return `${fmt0(b / 1e6)} Mo`;
  if (b >= 1e3) return `${fmt0(b / 1e3)} Ko`;
  return `${b} o`;
}
/** "6,1 k" pour les jetons. */
export function fmtK(n: number): string {
  if (n >= 1000) return `${fmt1(n / 1000).replace(/,0$/, '')} k`;
  return String(n);
}
export function fmtClock(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
}
export function fmtRelative(ms: number, now = Date.now()): string {
  const s = Math.round((now - ms) / 1000);
  if (s < 45) return "à l'instant";
  const m = Math.round(s / 60);
  if (m < 60) return `il y a ${m} min`;
  const h = Math.round(m / 60);
  if (h < 24) return `il y a ${h} h`;
  const d = Math.round(h / 24);
  if (d === 1) return 'hier';
  if (d < 30) return `il y a ${d} jours`;
  return new Date(ms).toLocaleDateString('fr-FR');
}
/** Pluriel simple : plural(2, 'erreur') -> "2 erreurs". */
export function plural(n: number, word: string, pluralWord = word + 's'): string {
  return `${n} ${n > 1 ? pluralWord : word}`;
}
export function basename(rel: string): string {
  const i = Math.max(rel.lastIndexOf('/'), rel.lastIndexOf('\\'));
  return i >= 0 ? rel.slice(i + 1) : rel;
}
export function dirname(rel: string): string {
  const i = rel.lastIndexOf('/');
  return i >= 0 ? rel.slice(0, i) : '';
}
export function clamp(v: number, lo: number, hi: number) {
  return Math.max(lo, Math.min(hi, v));
}
