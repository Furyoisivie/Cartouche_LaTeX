// SPDX-License-Identifier: GPL-3.0-or-later
// Le frontend ne construit jamais d'AbsPath (3.4.1) ; ces aides ne servent qu'à l'affichage.
export function ext(rel: string): string {
  const b = rel.split('/').pop() ?? '';
  const i = b.lastIndexOf('.');
  return i > 0 ? b.slice(i + 1).toLowerCase() : '';
}
export function isTexLike(rel: string): boolean {
  return ['tex', 'sty', 'cls', 'bib', 'ltx', 'dtx', 'bbx', 'cbx', 'def'].includes(ext(rel));
}
export function isCompilable(rel: string): boolean {
  return ['tex', 'bib', 'sty', 'cls', 'png', 'jpg', 'jpeg', 'pdf', 'eps', 'svg'].includes(ext(rel));
}
/** Résout un chemin relatif au dossier d'un fichier (`sections/a.tex` + `../b.tex`). */
export function joinRel(baseFile: string, rel: string): string {
  const dir = baseFile.includes('/') ? baseFile.slice(0, baseFile.lastIndexOf('/')).split('/') : [];
  for (const p of rel.split('/')) {
    if (p === '..') dir.pop();
    else if (p && p !== '.') dir.push(p);
  }
  return dir.join('/');
}
