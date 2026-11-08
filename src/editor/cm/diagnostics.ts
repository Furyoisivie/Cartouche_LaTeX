// SPDX-License-Identifier: GPL-3.0-or-later
// Diagnostics en ligne (ED-12, ED-13) alimentés par compile://finished, sans source de lint interne.
import { setDiagnostics, type Diagnostic as CmDiagnostic } from '@codemirror/lint';
import type { EditorState, Text, TransactionSpec } from '@codemirror/state';
import { EditorView, ViewPlugin, type ViewUpdate } from '@codemirror/view';
import type { Diagnostic } from '../../ipc/types';

export interface DiagnosticActions {
  explain(d: Diagnostic): void;
  fix(d: Diagnostic): void;
  ignore(d: Diagnostic): void;
  showLog(d: Diagnostic): void;
}
let actions: DiagnosticActions = { explain: () => {}, fix: () => {}, ignore: () => {}, showLog: () => {} };
export function setDiagnosticActions(a: DiagnosticActions): void {
  actions = a;
}

const severityOf = (s: Diagnostic['severity']): CmDiagnostic['severity'] =>
  s === 'error' ? 'error' : s === 'warning' ? 'warning' : 'info';

/** Étendue : commande fautive si elle est trouvée sur la ligne, sinon la ligne entière (sans indentation). */
export function diagnosticRange(doc: Text, d: Diagnostic): { from: number; to: number } | null {
  if (d.line === null || d.line < 1) return null;
  const n = Math.min(d.line, doc.lines);
  const line = doc.line(n);
  if (d.command) {
    const i = line.text.indexOf(d.command);
    if (i >= 0) {
      // On inclut l'argument immédiat ({...}) pour un soulignement lisible.
      let end = i + d.command.length;
      const rest = line.text.slice(end);
      const m = rest.match(/^\{[^{}]*\}/);
      if (m) end += m[0].length;
      return { from: line.from + i, to: line.from + end };
    }
  }
  if (d.code === 'undefinedReference' || d.code === 'undefinedCitation') {
    const m = d.message.match(/[`'‘]([^'’]+)['’]/);
    if (m) {
      const i = line.text.indexOf(m[1]);
      if (i >= 0) {
        const start = line.text.lastIndexOf('\\', i);
        const close = line.text.indexOf('}', i);
        return { from: line.from + (start >= 0 ? start : i), to: line.from + (close >= 0 ? close + 1 : i + m[1].length) };
      }
    }
  }
  if (d.code === 'missingDollar') {
    const i = line.text.lastIndexOf('$');
    if (i >= 0) return { from: line.from + i, to: Math.min(line.to, line.from + i + 1 + (line.text.slice(i + 1).match(/^\S+/)?.[0].length ?? 0)) };
  }
  const lead = line.text.match(/^\s*/)![0].length;
  return { from: line.from + lead, to: Math.max(line.from + lead, line.to) };
}

const GLYPH: Record<Diagnostic['severity'], string> = { error: 'g-err', warning: 'g-warn', badbox: 'g-info', info: 'g-info' };

function renderDiagnostic(d: Diagnostic): HTMLElement {
  const root = document.createElement('div');
  root.className = 'hover-card diag-card';
  const head = document.createElement('div');
  head.className = 'hc-h';
  const g = document.createElement('span');
  g.className = `g ${GLYPH[d.severity]}`;
  const txt = document.createElement('div');
  const b = document.createElement('b');
  b.textContent = d.message;
  txt.append(b);
  if (d.package) {
    const p = document.createElement('div');
    p.className = 'hc-sub';
    p.textContent = `Paquet ${d.package}`;
    txt.append(p);
  }
  head.append(g, txt);
  root.append(head);
  const raw = d.raw.split('\n').slice(0, 2).join('\n');
  if (raw) {
    const pre = document.createElement('pre');
    pre.textContent = raw;
    pre.style.borderLeftColor = `var(--${d.severity === 'error' ? 'err' : d.severity === 'warning' ? 'warn' : 'info'})`;
    root.append(pre);
  }
  const acts = document.createElement('div');
  acts.className = 'hc-a';
  const btn = (label: string, key: string | null, fn: () => void, cls = 'btn') => {
    const x = document.createElement('button');
    x.className = cls;
    x.textContent = label;
    if (key) {
      const k = document.createElement('kbd');
      k.textContent = key;
      x.append(k);
    }
    x.addEventListener('mousedown', (e) => e.preventDefault());
    x.addEventListener('click', fn);
    return x;
  };
  acts.append(btn('Expliquer', 'E', () => actions.explain(d)), btn("Corriger avec l'IA", 'C', () => actions.fix(d)));
  if (d.severity !== 'error') acts.append(btn('Ignorer', null, () => actions.ignore(d), 'btn ghost'));
  acts.append(btn('Voir dans le journal', null, () => actions.showLog(d), 'btn ghost'));
  const grow = document.createElement('span');
  grow.className = 'grow';
  const src = document.createElement('span');
  src.className = 'src';
  src.textContent = 'Ctrl+. depuis le clavier';
  acts.append(grow, src);
  root.append(acts);
  return root;
}

/** Convertit les diagnostics d'un fichier vers CodeMirror. */
export function toCmDiagnostics(doc: Text, list: Diagnostic[]): CmDiagnostic[] {
  const out: CmDiagnostic[] = [];
  for (const d of list) {
    const r = diagnosticRange(doc, d);
    if (!r) continue;
    out.push({
      from: r.from,
      to: r.to,
      severity: severityOf(d.severity),
      message: d.message,
      source: d.id,
      markClass: d.severity === 'badbox' ? 'cm-badbox' : undefined,
      renderMessage: () => renderDiagnostic(d),
    });
  }
  return out.sort((a, b) => a.from - b.from);
}

export function diagnosticsTransaction(state: EditorState, list: Diagnostic[]): TransactionSpec {
  return setDiagnostics(state, toCmDiagnostics(state.doc, list));
}

/** Repères de barre de défilement (ED-12) : diagnostics et lignes modifiées par un agent. */
export interface ScrollMark { line: number; cls: 'err' | 'warn' | 'info' | 'agent'; }
let markSource: (state: EditorState) => ScrollMark[] = () => [];
export function setScrollMarkSource(fn: (state: EditorState) => ScrollMark[]): void {
  markSource = fn;
}

export const scrollMarks = ViewPlugin.fromClass(
  class {
    dom: HTMLElement;
    constructor(readonly view: EditorView) {
      this.dom = document.createElement('div');
      this.dom.className = 'scroll-marks';
      this.dom.setAttribute('aria-hidden', 'true');
      view.dom.appendChild(this.dom);
      this.draw();
    }
    update(u: ViewUpdate) {
      if (u.docChanged || u.transactions.some((t) => t.effects.length) || u.geometryChanged) this.draw();
    }
    draw() {
      const marks = markSource(this.view.state);
      const total = Math.max(1, this.view.state.doc.lines);
      const frag = document.createDocumentFragment();
      for (const m of marks) {
        const i = document.createElement('i');
        i.className = 'sm-' + m.cls;
        i.style.top = `${((m.line - 1) / total) * 100}%`;
        frag.append(i);
      }
      this.dom.replaceChildren(frag);
    }
    destroy() {
      this.dom.remove();
    }
  },
);
