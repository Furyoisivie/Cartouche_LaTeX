// SPDX-License-Identifier: GPL-3.0-or-later
// Repliement maison (ED-02) : environnements \begin/\end, sections jusqu'à la suivante de niveau inférieur
// ou égal, marqueurs %BEGIN_FOLD / %END_FOLD.
import { foldService } from '@codemirror/language';
import type { EditorState, Text } from '@codemirror/state';

const SECTION_LEVEL: Record<string, number> = {
  part: 0, chapter: 1, section: 2, subsection: 3, subsubsection: 4, paragraph: 5, subparagraph: 6,
};
const SEC_RE = /^\s*\\(part|chapter|section|subsection|subsubsection|paragraph|subparagraph)\*?\s*[[{]/;
const BEGIN_RE = /\\begin\{([^}]+)\}/;
const stripComment = (s: string) => s.replace(/(^|[^\\])%.*$/, '$1');

function findEnvEnd(doc: Text, fromLine: number, name: string): number | null {
  let depth = 0;
  const open = `\\begin{${name}}`;
  const close = `\\end{${name}}`;
  for (let n = fromLine; n <= doc.lines; n++) {
    const text = stripComment(doc.line(n).text);
    let i = 0;
    while (i < text.length) {
      const o = text.indexOf(open, i);
      const c = text.indexOf(close, i);
      if (o < 0 && c < 0) break;
      if (o >= 0 && (c < 0 || o < c)) { depth++; i = o + open.length; }
      else { depth--; if (depth === 0) return n; i = c + close.length; }
    }
  }
  return null;
}

export function latexFoldRange(state: EditorState, lineStart: number): { from: number; to: number } | null {
  const doc = state.doc;
  const line = doc.lineAt(lineStart);
  const text = stripComment(line.text);
  // Marqueurs
  if (/^\s*%BEGIN_FOLD/.test(line.text)) {
    let depth = 0;
    for (let n = line.number; n <= doc.lines; n++) {
      const t = doc.line(n).text;
      if (/^\s*%BEGIN_FOLD/.test(t)) depth++;
      if (/^\s*%END_FOLD/.test(t) && --depth === 0) {
        return n > line.number ? { from: line.to, to: doc.line(n).from - 1 } : null;
      }
    }
    return null;
  }
  // Sections
  const sec = text.match(SEC_RE);
  if (sec) {
    const lvl = SECTION_LEVEL[sec[1]];
    let end = doc.lines;
    for (let n = line.number + 1; n <= doc.lines; n++) {
      const t = stripComment(doc.line(n).text);
      const m = t.match(SEC_RE);
      if ((m && SECTION_LEVEL[m[1]] <= lvl) || /\\(end\{document\}|appendix\b)/.test(t)) { end = n - 1; break; }
    }
    while (end > line.number && doc.line(end).text.trim() === '') end--;
    return end > line.number ? { from: line.to, to: doc.line(end).to } : null;
  }
  // Environnements
  const b = text.match(BEGIN_RE);
  if (b && b[1] !== 'document') {
    const endLine = findEnvEnd(doc, line.number, b[1]);
    if (endLine && endLine > line.number) return { from: line.to, to: doc.line(endLine).from - 1 > line.to ? doc.line(endLine - 1).to : line.to };
  }
  return null;
}

export const latexFolding = foldService.of((state, lineStart) => {
  const r = latexFoldRange(state, lineStart);
  return r && r.to > r.from ? r : null;
});
