// SPDX-License-Identifier: GPL-3.0-or-later
// Conversions de colonnes : le contrat IPC utilise des colonnes 0-based en unités de code UTF-16
// (convention CodeMirror) ; la barre d'état affiche des colonnes 1-based en points de code (ED-15).

/** Nombre de points de code dans les `utf16Col` premières unités de `line`. */
export function utf16ToCodePoints(line: string, utf16Col: number): number {
  let cp = 0;
  for (let i = 0; i < utf16Col && i < line.length; i++) {
    const c = line.charCodeAt(i);
    if (c >= 0xd800 && c <= 0xdbff && i + 1 < line.length) {
      const n = line.charCodeAt(i + 1);
      if (n >= 0xdc00 && n <= 0xdfff) i++;
    }
    cp++;
  }
  return cp;
}
/** Colonne UTF-16 correspondant à `cpCol` points de code. */
export function codePointsToUtf16(line: string, cpCol: number): number {
  let i = 0;
  for (let cp = 0; cp < cpCol && i < line.length; cp++) {
    const c = line.charCodeAt(i);
    i += c >= 0xd800 && c <= 0xdbff && i + 1 < line.length ? 2 : 1;
  }
  return i;
}
/** Colonne affichée (1-based, points de code) pour une colonne UTF-16 0-based. */
export const displayColumn = (line: string, utf16Col: number) => utf16ToCodePoints(line, utf16Col) + 1;
