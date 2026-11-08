// SPDX-License-Identifier: GPL-3.0-or-later
// Complétion de base (ED-11) : commandes, environnements, labels, clés .bib, noms de fichiers, mots du document.
import {
  autocompletion, completeAnyWord, snippetCompletion, type Completion, type CompletionContext, type CompletionResult,
} from '@codemirror/autocomplete';
import { LATEX_COMMANDS, LATEX_ENVIRONMENTS, commandSnippet } from './latexCommands';

export interface CompletionProviders {
  labels(): string[];
  bibKeys(): string[];
  files(kind: 'tex' | 'image' | 'any'): string[];
}
let providers: CompletionProviders = { labels: () => [], bibKeys: () => [], files: () => [] };
export function setCompletionProviders(p: CompletionProviders): void {
  providers = p;
}

const COMMAND_OPTIONS: Completion[] = LATEX_COMMANDS.map((c) =>
  snippetCompletion(commandSnippet(c), {
    label: '\\' + c.name,
    detail: c.pkg ?? (c.signature ? c.signature : undefined),
    type: 'keyword',
    boost: ['section', 'label', 'ref', 'cite', 'begin', 'textbf', 'emph', 'frac', 'item', 'qty'].includes(c.name) ? 2 : 0,
  }),
);
const ENV_OPTIONS: Completion[] = LATEX_ENVIRONMENTS.map((e) => ({ label: e.name, detail: e.pkg ?? undefined, type: 'type' }));

/** Paire complète \begin{x}...\end{x} (Ctrl+Alt+Espace). */
export const ENV_PAIR_OPTIONS: Completion[] = LATEX_ENVIRONMENTS.map((e) =>
  snippetCompletion(`\\begin{${e.name}}${e.args.replace(/\{\}/g, '{${}}').replace(/\[htbp\]/, '[${htbp}]')}\n\t\${}\n\\end{${e.name}}`, {
    label: e.name,
    detail: 'environnement',
    type: 'type',
  }),
);

const ARG_RE = /\\(\w+\*?)(?:\[[^\]]*\])?\{([^{}]*)$/;
const REF_CMDS = new Set(['ref', 'eqref', 'autoref', 'cref', 'Cref', 'pageref', 'nameref', 'cpageref', 'ikerref']);
const CITE_CMDS = new Set(['cite', 'citep', 'citet', 'parencite', 'textcite', 'autocite', 'footcite', 'nocite']);

/** Mode demandé pour la prochaine complétion explicite (Ctrl+Alt+Espace, Alt+Shift+Espace). */
let requested: 'envPair' | 'word' | null = null;
export function requestCompletionMode(m: 'envPair' | 'word'): void {
  requested = m;
}

export function latexCompletionSource(ctx: CompletionContext): CompletionResult | null | Promise<CompletionResult | null> {
  if (requested && ctx.explicit) {
    const m = requested;
    requested = null;
    return m === 'envPair' ? envPairSource(ctx) : completeAnyWord(ctx);
  }
  const line = ctx.state.doc.lineAt(ctx.pos);
  const before = line.text.slice(0, ctx.pos - line.from);
  // Dans un commentaire : rien
  if (/(^|[^\\])%/.test(before)) return null;
  const arg = before.match(ARG_RE);
  if (arg) {
    const cmd = arg[1];
    const typed = arg[2];
    // Dernier élément d'une liste séparée par des virgules (\cite{a,b|)
    const lastComma = typed.lastIndexOf(',');
    const from = ctx.pos - (typed.length - (lastComma + 1));
    let options: Completion[] | null = null;
    if (cmd === 'begin' || cmd === 'end') options = ENV_OPTIONS;
    else if (REF_CMDS.has(cmd)) options = providers.labels().map((l) => ({ label: l, type: 'variable' }));
    else if (CITE_CMDS.has(cmd)) options = providers.bibKeys().map((k) => ({ label: k, type: 'text' }));
    else if (cmd === 'input' || cmd === 'include' || cmd === 'subfile')
      options = providers.files('tex').map((f) => ({ label: cmd === 'include' || /\.tex$/.test(f) ? f.replace(/\.tex$/, '') : f, detail: f, type: 'text' }));
    else if (cmd === 'includegraphics') options = providers.files('image').map((f) => ({ label: f, type: 'text' }));
    if (options) return { from: lastComma >= 0 ? from : ctx.pos - typed.length, options, validFor: /^[\w:./-]*$/ };
  }
  const word = ctx.matchBefore(/\\[a-zA-Z@]*\*?/);
  if (word && (word.to - word.from >= 2 || ctx.explicit)) {
    return { from: word.from, options: COMMAND_OPTIONS, validFor: /^\\[a-zA-Z@]*\*?$/ };
  }
  return null;
}

/** Ctrl+Alt+Espace : complète une paire d'environnement à la position du curseur. */
export function envPairSource(ctx: CompletionContext): CompletionResult | null {
  const w = ctx.matchBefore(/[a-zA-Z*]*/);
  return { from: w ? w.from : ctx.pos, options: ENV_PAIR_OPTIONS, validFor: /^[a-zA-Z*]*$/ };
}

export { completeAnyWord };

export const latexAutocompletion = () =>
  autocompletion({
    override: [latexCompletionSource],
    activateOnTyping: true,
    defaultKeymap: true,
    icons: false,
    maxRenderedOptions: 80,
    closeOnBlur: true,
  });
