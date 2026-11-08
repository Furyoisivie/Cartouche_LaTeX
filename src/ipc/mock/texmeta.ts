// SPDX-License-Identifier: GPL-3.0-or-later
// Analyse statique simplifiée des sources pour le backend simulé (équivalent réduit de crates/texmeta).
import type { MagicComments, OutlineKind, OutlineNode, RootReason } from '../types';

export function magicOf(text: string): MagicComments {
  const m: MagicComments = { root: null, program: null, programRaw: null, spellcheck: null, encoding: null, bibProgram: null, lwRecipe: null };
  const lines = text.split('\n').slice(0, 20);
  for (const ln of lines) {
    const r = ln.match(/^\s*%\s*!\s*tex\s+(\w+)\s*=\s*(.+?)\s*$/i);
    if (r) {
      const key = r[1].toLowerCase();
      const val = r[2];
      if (key === 'root') m.root = val;
      else if (key === 'program' || key === 'ts-program') {
        m.programRaw = val;
        const v = val.toLowerCase();
        m.program = (['pdflatex', 'xelatex', 'lualatex', 'latex', 'tectonic'].includes(v) ? v : null) as MagicComments['program'];
      } else if (key === 'spellcheck') m.spellcheck = val;
      else if (key === 'encoding') m.encoding = val;
    }
    const b = ln.match(/^\s*%\s*!\s*bib\s+program\s*=\s*(\w+)/i);
    if (b) m.bibProgram = b[1].toLowerCase() === 'biber' ? 'biber' : 'bibtex';
    const lw = ln.match(/^\s*%\s*!LW\s+recipe\s*=\s*(.+)$/);
    if (lw) m.lwRecipe = lw[1].trim();
  }
  return m;
}

const stripComments = (t: string) => t.split('\n').map((l) => l.replace(/(^|[^\\])%.*$/, '$1')).join('\n');

function resolveInclude(arg: string, files: Record<string, string>): string | null {
  const a = arg.trim().replace(/^\.\//, '');
  if (files[a]) return a;
  if (files[a + '.tex']) return a + '.tex';
  return null;
}

export function directIncludes(text: string, files: Record<string, string>): string[] {
  const out: string[] = [];
  for (const m of stripComments(text).matchAll(/\\(?:input|include|subfile)\s*\{([^}]+)\}/g)) {
    const r = resolveInclude(m[1], files);
    if (r) out.push(r);
  }
  return out;
}

export function includesOf(files: Record<string, string>, root: string): string[] {
  const seen = new Set<string>([root]);
  const order: string[] = [];
  const visit = (rel: string) => {
    for (const inc of directIncludes(files[rel] ?? '', files)) {
      if (seen.has(inc)) continue;
      seen.add(inc);
      order.push(inc);
      visit(inc);
    }
  };
  visit(root);
  return order;
}

export function detectRoot(files: Record<string, string>, active: string | null, explicit: string | null): { rootRel: string | null; reason: RootReason; candidates: string[] } {
  const tex = Object.keys(files).filter((r) => r.endsWith('.tex'));
  const candidates = tex.filter((r) => /\\documentclass/.test(stripComments(files[r])));
  if (explicit) return { rootRel: explicit, reason: 'explicit', candidates };
  if (active) {
    const mg = magicOf(files[active] ?? '');
    if (mg.root) {
      const dir = active.includes('/') ? active.slice(0, active.lastIndexOf('/') + 1) : '';
      const parts = (dir + mg.root).split('/');
      const norm: string[] = [];
      for (const p of parts) { if (p === '..') norm.pop(); else if (p && p !== '.') norm.push(p); }
      const r = norm.join('/');
      if (files[r]) return { rootRel: r, reason: 'magicComment', candidates };
    }
    const incl = candidates.find((c) => includesOf(files, c).includes(active));
    if (incl) return { rootRel: incl, reason: 'includesActive', candidates };
    if (candidates.includes(active)) return { rootRel: active, reason: 'activeHasDocumentclass', candidates };
  }
  if (candidates.length === 1) return { rootRel: candidates[0], reason: 'singleCandidate', candidates };
  const named = candidates.find((c) => /^(main|rapport|memoire)\.tex$/.test(c.split('/').pop() ?? ''));
  if (named) return { rootRel: named, reason: 'nameHeuristic', candidates };
  if (candidates.length > 1) return { rootRel: null, reason: 'ambiguous', candidates };
  return { rootRel: null, reason: 'none', candidates };
}

const LEVEL: Record<string, number> = { part: 0, chapter: 1, section: 2, subsection: 3, subsubsection: 4, paragraph: 5 };

export function buildOutline(files: Record<string, string>, root: string): OutlineNode[] {
  let n = 0;
  const id = () => 'o' + n++;
  const nodes: OutlineNode[] = [];
  // Préambule
  const rootText = files[root] ?? '';
  const preEnd = rootText.indexOf('\\begin{document}');
  const pre = stripComments(preEnd >= 0 ? rootText.slice(0, preEnd) : '');
  const preNode: OutlineNode = { id: id(), kind: 'preamble', level: 0, title: 'Préambule', rel: root, line: 1, starred: false, children: [] };
  const lineAt = (text: string, idx: number) => text.slice(0, idx).split('\n').length;
  for (const m of pre.matchAll(/\\documentclass(?:\[[^\]]*\])?\{([^}]+)\}/g))
    preNode.children.push({ id: id(), kind: 'documentclass', level: 1, title: m[1], rel: root, line: lineAt(pre, m.index ?? 0), starred: false, children: [] });
  for (const m of pre.matchAll(/\\usepackage(?:\[[^\]]*\])?\{([^}]+)\}/g)) {
    for (const p of m[1].split(',')) {
      const name = p.trim();
      const local = files[name + '.sty'] !== undefined;
      preNode.children.push({ id: id(), kind: local ? 'localSty' : 'package', level: 1, title: local ? name + '.sty' : name, rel: root, line: lineAt(pre, m.index ?? 0), starred: false, children: [] });
    }
  }
  nodes.push(preNode);

  // Corps : parcours dans l'ordre d'inclusion
  const stack: OutlineNode[] = [];
  const push = (node: OutlineNode) => {
    if (LEVEL[node.kind] !== undefined || node.kind === 'appendix') {
      while (stack.length && stack[stack.length - 1].level >= node.level) stack.pop();
      (stack.length ? stack[stack.length - 1].children : nodes).push(node);
      if (node.kind !== 'appendix') stack.push(node);
    } else {
      (stack.length ? stack[stack.length - 1].children : nodes).push(node);
    }
  };
  const visit = (rel: string, depth: number) => {
    if (depth > 20) return;
    const text = files[rel] ?? '';
    const lines = text.split('\n');
    const start = rel === root && preEnd >= 0 ? lineAt(rootText, preEnd) : 0;
    let figure: OutlineNode | null = null;
    for (let i = start; i < lines.length; i++) {
      const raw = lines[i];
      const line = i + 1;
      const todo = raw.match(/%\s*TODO\s*:?\s*(.*)$/i);
      if (todo) push({ id: id(), kind: 'todo', level: 9, title: 'TODO ' + todo[1].trim(), rel, line, starred: false, children: [] });
      const code = raw.replace(/(^|[^\\])%.*$/, '$1');
      for (const m of code.matchAll(/\\(part|chapter|section|subsection|subsubsection|paragraph)(\*?)\s*(?:\[[^\]]*\])?\{([^}]*)\}/g)) {
        push({ id: id(), kind: m[1] as OutlineKind, level: LEVEL[m[1]], title: m[3], rel, line, starred: m[2] === '*', children: [] });
      }
      if (/\\appendix\b/.test(code)) push({ id: id(), kind: 'appendix', level: 1, title: 'Annexes', rel, line, starred: false, children: [] });
      const fig = code.match(/\\begin\{(figure|table)\*?\}/);
      if (fig) figure = { id: id(), kind: fig[1] as OutlineKind, level: 9, title: fig[1] === 'figure' ? 'Figure' : 'Tableau', rel, line, starred: false, children: [] };
      const cap = code.match(/\\caption\{([^}]*)\}/);
      if (cap && figure) figure.title = cap[1].length > 60 ? cap[1].slice(0, 59) + '…' : cap[1];
      for (const m of code.matchAll(/\\label\{([^}]+)\}/g)) {
        if (figure) { figure.title = figure.title + '  ' + m[1]; }
        else push({ id: id(), kind: 'label', level: 9, title: m[1], rel, line, starred: false, children: [] });
      }
      if (figure && /\\end\{(figure|table)\*?\}/.test(code)) { push(figure); figure = null; }
      for (const m of code.matchAll(/\\todo\{([^}]*)\}/g)) push({ id: id(), kind: 'todo', level: 9, title: 'TODO ' + m[1], rel, line, starred: false, children: [] });
      for (const m of code.matchAll(/\\(?:input|include|subfile)\s*\{([^}]+)\}/g)) {
        const r = resolveInclude(m[1], files);
        if (r) visit(r, depth + 1);
      }
    }
  };
  visit(root, 0);
  return nodes;
}
