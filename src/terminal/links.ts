// SPDX-License-Identifier: GPL-3.0-or-later
// Liens `fichier.tex:42` ou `fichier.tex:42:7` dans le terminal (TRM-06) : chemins relatifs au projet ou
// absolus, avec espaces si entre guillemets.

export interface FileLink { text: string; start: number; end: number; path: string; line: number; column: number | null; }

const EXT = '(?:tex|sty|cls|bib|log|ltx|dtx|bbx|cbx|txt|md)';
const QUOTED = new RegExp(`(["'])([^"'\\n]+?\\.${EXT})\\1:(\\d+)(?::(\\d+))?`, 'g');
const BARE = new RegExp(`((?:[A-Za-z]:[\\\\/])?(?:\\.{0,2}[\\\\/])?[\\w\\-.\\\\/À-ÿ]+\\.${EXT}):(\\d+)(?::(\\d+))?`, 'g');

export function findFileLinks(line: string): FileLink[] {
  const out: FileLink[] = [];
  const taken: [number, number][] = [];
  for (const m of line.matchAll(QUOTED)) {
    const start = m.index ?? 0;
    out.push({ text: m[0], start, end: start + m[0].length, path: m[2], line: Number(m[3]), column: m[4] ? Number(m[4]) : null });
    taken.push([start, start + m[0].length]);
  }
  for (const m of line.matchAll(BARE)) {
    const start = m.index ?? 0;
    if (taken.some(([a, b]) => start >= a && start < b)) continue;
    out.push({ text: m[0], start, end: start + m[0].length, path: m[1], line: Number(m[2]), column: m[3] ? Number(m[3]) : null });
  }
  return out.sort((a, b) => a.start - b.start);
}

/** Convertit un chemin du terminal en chemin relatif au projet (ou null s'il en sort). */
export function toProjectRel(path: string, projectDir: string | null, cwdRel = ''): string | null {
  let p = path.replace(/\\/g, '/');
  if (projectDir) {
    const pd = projectDir.replace(/\\/g, '/').replace(/\/$/, '');
    if (p.toLowerCase().startsWith(pd.toLowerCase() + '/')) return p.slice(pd.length + 1);
  }
  if (/^[A-Za-z]:\//.test(p) || p.startsWith('/')) return null;
  p = p.replace(/^\.\//, '');
  const parts = (cwdRel ? cwdRel + '/' + p : p).split('/');
  const stack: string[] = [];
  for (const s of parts) {
    if (s === '..') {
      if (!stack.length) return null;
      stack.pop();
    } else if (s && s !== '.') stack.push(s);
  }
  return stack.join('/');
}
