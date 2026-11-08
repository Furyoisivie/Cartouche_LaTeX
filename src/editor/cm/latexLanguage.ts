// SPDX-License-Identifier: GPL-3.0-or-later
// Langage LaTeX : mode `stex` de @codemirror/legacy-modes (MIT) via StreamLanguage (section 2 : pas de
// codemirror-lang-latex, AGPL). Une enveloppe affine les jetons pour atteindre les catégories UX 2.3 :
// commande, commande de structure, environnement, math, commentaire, clé d'option, nombre, caractère
// spécial, accolades, label/référence.
import { StreamLanguage, type StreamParser, type StringStream } from '@codemirror/language';
import { stex } from '@codemirror/legacy-modes/mode/stex';
import { Tag, tags } from '@lezer/highlight';

export const latexTags = {
  command: Tag.define(),
  structure: Tag.define(),
  envName: Tag.define(),
  math: Tag.define(),
  mathCommand: Tag.define(),
  key: Tag.define(),
  number: Tag.define(),
  special: Tag.define(),
  labelName: Tag.define(),
  packageName: Tag.define(),
};

const STRUCTURE = /^\\(part|chapter|section|subsection|subsubsection|paragraph|subparagraph)\*?$/;
const MATH_ENVS = /^(equation|align|gather|multline|flalign|alignat|eqnarray|displaymath|math)\*?$/;
const LABEL_PLUGINS = new Set(['label', 'ref', 'eqref', 'cite', 'bibitem', 'Bibitem', 'RBibitem']);

interface Wrapped {
  inner: any;
  /** Profondeur de mode math ($...$, \[...\]) */
  inlineMath: boolean;
  /** Environnement mathématique ouvert (equation, align...) */
  envMath: number;
  /** Dernier nom d'environnement lu après \begin ou \end */
  lastCmd: string | null;
}

const base = stex as StreamParser<any>;

function topPlugin(inner: any): string | null {
  const st = inner?.cmdState as { name: string }[] | undefined;
  if (!st) return null;
  for (let i = st.length - 1; i >= 0; i--) if (st[i].name !== 'DEFAULT') return st[i].name;
  return null;
}

export const latexParser: StreamParser<Wrapped> = {
  name: 'latex',
  startState: (indentUnit: number) => ({ inner: base.startState!(indentUnit), inlineMath: false, envMath: 0, lastCmd: null }),
  copyState: (s) => ({ inner: base.copyState!(s.inner), inlineMath: s.inlineMath, envMath: s.envMath, lastCmd: s.lastCmd }),
  blankLine: (s, indentUnit) => base.blankLine?.(s.inner, indentUnit),
  token(stream: StringStream, s: Wrapped): string | null {
    const style = base.token(stream, s.inner) as string | null;
    const cur = stream.current();
    const math = s.inlineMath || s.envMath > 0;
    switch (style) {
      case 'comment':
        return 'comment';
      case 'keyword':
        // Délimiteur de mode math : bascule
        s.inlineMath = !s.inlineMath;
        return 'special';
      case 'tag': {
        if (cur === '\\\\' || /^\\[$&%#{}_,;!/]$/.test(cur)) return 'special';
        if (math) return /^[\^_&]$/.test(cur) ? 'special' : 'mathCommand';
        if (cur === '\\begin' || cur === '\\end') s.lastCmd = cur;
        else s.lastCmd = null;
        if (STRUCTURE.test(cur)) return 'structure';
        return 'command';
      }
      case 'atom': {
        const plug = topPlugin(s.inner);
        if (/^\d/.test(cur)) return 'number';
        if (plug === 'begin' || plug === 'end') {
          if (MATH_ENVS.test(cur)) s.envMath = Math.max(0, s.envMath + (plug === 'begin' ? 1 : -1));
          return 'envName';
        }
        if (plug && LABEL_PLUGINS.has(plug)) return 'labelName';
        if (plug === 'usepackage' || plug === 'documentclass') return 'packageName';
        return 'envName';
      }
      case 'number':
        return 'number';
      case 'variableName.special':
        return 'math';
      case 'bracket':
        return 'bracket';
      case 'error':
        return math ? 'math' : null;
      default: {
        if (cur === '&' || cur === '~' || cur === '#') return 'special';
        if (/^[\w-]+$/.test(cur) && stream.peek() === '=') return 'key';
        if (math && cur.trim()) return 'math';
        return style;
      }
    }
  },
  languageData: { commentTokens: { line: '%' }, closeBrackets: { brackets: ['(', '[', '{', '$'] } },
  tokenTable: {
    command: latexTags.command,
    structure: latexTags.structure,
    envName: latexTags.envName,
    math: latexTags.math,
    mathCommand: latexTags.mathCommand,
    key: latexTags.key,
    number: latexTags.number,
    special: latexTags.special,
    labelName: latexTags.labelName,
    packageName: latexTags.packageName,
    comment: tags.comment,
    bracket: tags.bracket,
  },
};

export const latexLanguage = StreamLanguage.define(latexParser);

/** Fichiers .bib : coloration minimale (type d'entrée, clé, champ). */
export const bibLanguage = StreamLanguage.define<{ inEntry: boolean }>({
  name: 'bibtex',
  startState: () => ({ inEntry: false }),
  token(stream) {
    if (stream.match(/^@\w+/)) return 'command';
    if (stream.match(/^%.*/)) return 'comment';
    if (stream.match(/^[\w-]+(?=\s*=)/)) return 'key';
    if (stream.match(/^\d+/)) return 'number';
    if (stream.match(/^[{}]/)) return 'bracket';
    stream.next();
    return null;
  },
  languageData: { commentTokens: { line: '%' } },
  tokenTable: { command: latexTags.command, key: latexTags.key, number: latexTags.number, bracket: tags.bracket },
});
