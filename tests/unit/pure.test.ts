// SPDX-License-Identifier: GPL-3.0-or-later
// fuzzy, utf16, coords, buffers, markdown, contexte, prompts, folding, diagnostics, liens terminal.
import { describe, expect, it } from 'vitest';
import { EditorState, Text } from '@codemirror/state';
import { fuzzyMatch, fuzzyRank } from '../../src/palette/fuzzy';
import { codePointsToUtf16, displayColumn, utf16ToCodePoints } from '../../src/util/utf16';
import { PT_PER_CM, flipY, formatCoords, pdfToScreen, rulerTicks, screenToPdf, textWidthZoom } from '../../src/pdf/coords';
import { decideExternal, minimalChange, guessAgent } from '../../src/editor/buffers';
import { segment } from '../../src/assistant/markdown';
import { buildContext, estimateTokens, parseMentions, preambleOf, truncateAround, type ContextInput } from '../../src/assistant/context';
import { PROMPT_VERSION, SYSTEM_PROMPT, buildMessages, fitHistory } from '../../src/assistant/prompts';
import { latexFoldRange } from '../../src/editor/cm/folding';
import { diagnosticRange } from '../../src/editor/cm/diagnostics';
import { findFileLinks, toProjectRel } from '../../src/terminal/links';
import { classifyTermKey } from '../../src/terminal/keys';
import { changedLines } from '../../src/editor/cm/agentGutter';
import { stepProblem, visibleProblems } from '../../src/state/diagnostics';
import { fmtDuration, fmtK, plural } from '../../src/util/text';
import type { ChatMessage, Diagnostic } from '../../src/ipc/types';

describe('correspondance floue (PAL-01, PAL-02)', () => {
  it('trouve une sous-séquence et privilégie les débuts de mots et le nom de fichier', () => {
    expect(fuzzyMatch('dim', 'sections/dimensionnement.tex')).not.toBeNull();
    expect(fuzzyMatch('xyz', 'sections/dimensionnement.tex')).toBeNull();
    const r = fuzzyRank('dim', ['sections/dimensionnement.tex', 'docs/index.md', 'dimanche/a.tex'], (x) => x);
    expect(r[0].item).toBe('sections/dimensionnement.tex');
  });
  it('20 000 entrées en moins de 16 ms par frappe', () => {
    const files = Array.from({ length: 20000 }, (_, i) => `dossier${i % 50}/sous${i % 7}/fichier-${i}.tex`);
    const t0 = performance.now();
    fuzzyRank('fic12', files, (x) => x);
    const ms = performance.now() - t0;
    expect(ms).toBeLessThan(80); // marge pour la CI et jsdom ; la mesure de recette se fait dans WebView2
  });
});

describe('colonnes UTF-16 (3.4.1 point 6, ED-15)', () => {
  const line = 'a😀é\u0301b';
  it('convertit les colonnes avec emoji et caractères combinants', () => {
    expect(utf16ToCodePoints(line, 3)).toBe(2); // a + 😀 (2 unités)
    expect(codePointsToUtf16(line, 2)).toBe(3);
    expect(displayColumn(line, 0)).toBe(1);
    expect(displayColumn(line, 6)).toBe(6);
  });
});

describe('coordonnées PDF (PDF-05, PDF-06)', () => {
  const page = { width: 595.28, height: 841.89, rotation: 0 };
  it('formate en cm avec virgule décimale', () => {
    expect(formatCoords(cmToPtTest(4.21), cmToPtTest(9.63))).toBe('x = 4,21 cm, y = 9,63 cm');
  });
  it('écran vers points PDF et retour, rotation 0 et 90', () => {
    const p = screenToPdf(200, 300, 2, page);
    expect(p).toEqual({ x: 100, y: 150 });
    expect(pdfToScreen(p.x, p.y, 2, page)).toEqual({ x: 200, y: 300 });
    const rot = { ...page, rotation: 90 };
    const q = screenToPdf(200, 300, 2, rot);
    const back = pdfToScreen(q.x, q.y, 2, rot);
    expect(back.x).toBeCloseTo(200);
    expect(back.y).toBeCloseTo(300);
    expect(flipY(700, 841.89)).toBeCloseTo(141.89);
  });
  it('graduations tous les mm, demi-cm, cm', () => {
    const t = rulerTicks(PT_PER_CM * 2);
    expect(t.filter((x) => x.kind === 'cm').length).toBe(3);
    expect(t.filter((x) => x.kind === 'half').length).toBe(2);
  });
  it('largeur du texte : repli 85 %', () => {
    expect(textWidthZoom(500, { width: 600 }, null, 0)).toBeCloseTo(500 / 510);
  });
});
const cmToPtTest = (cm: number) => cm * PT_PER_CM;

describe('tampons et modifications externes (FS-08 à FS-10)', () => {
  it('décide recharger, conflit, suppression ou ignorer', () => {
    expect(decideExternal({ hash: 'a', dirty: false }, { kind: 'modified', hash: 'b' }).action).toBe('reload');
    expect(decideExternal({ hash: 'a', dirty: true }, { kind: 'modified', hash: 'b' }).action).toBe('conflict');
    expect(decideExternal({ hash: 'a', dirty: false }, { kind: 'modified', hash: 'a' }).action).toBe('ignore');
    expect(decideExternal({ hash: 'a', dirty: true }, { kind: 'removed', hash: null }).action).toBe('deleted');
  });
  it('changement minimal (préfixe et suffixe communs)', () => {
    expect(minimalChange('abcdef', 'abXYef')).toEqual({ from: 2, to: 4, insert: 'XY' });
    expect(minimalChange('same', 'same')).toBeNull();
  });
  it('lignes modifiées par un agent', () => {
    expect(changedLines(Text.of(['a', 'b', 'c']), Text.of(['a', 'B', 'c']))).toEqual([2]);
    expect(guessAgent('claude')).toBe('claude');
  });
});

describe('Markdown incrémental (AI-11)', () => {
  it('découpe en paragraphes terminés et blocs de code', () => {
    const s = segment('Para un.\n\nPara deux en cours', true);
    expect(s.map((x) => [x.kind, x.done])).toEqual([['md', true], ['md', false]]);
    const c = segment('Texte\n\n```latex\n\\frac{a}{b}\n```\n\nFin', false);
    expect(c.map((x) => x.kind)).toEqual(['md', 'code', 'md']);
    expect(c[1].lang).toBe('latex');
    const open = segment('```latex\n\\begin{', true);
    expect(open[0]).toMatchObject({ kind: 'code', done: false });
  });
});

describe('contexte de l\'assistant (AI-08, AI-09)', () => {
  const big = Array.from({ length: 9800 }, (_, i) => `ligne ${i + 1} du document avec du texte`).join('\n');
  const input = (o: Partial<ContextInput> = {}): ContextInput => ({
    activeRel: 'a.tex', activeText: '\\section{A}\ntexte', cursorLine: 1, selection: null, errors: [], fileText: () => null,
    rootRel: 'main.tex', rootText: '\\documentclass{article}\n\\usepackage{siunitx}\n\\begin{document}\nx\n\\end{document}',
    extraFiles: [], errorContextLines: 2, ...o,
  });
  it('étiquettes et préambule', () => {
    const r = buildContext(input(), { file: true, selection: false, errors: false, preamble: true, kb: false }, 16384, 10);
    expect(r.parts.map((p) => p.chip.kind)).toEqual(['file', 'preamble']);
    expect(preambleOf(input().rootText)).toContain('siunitx');
    expect(r.tokens).toBe(estimateTokens(r.parts.reduce((n, p) => n + p.text.length, 0) + 10 + 1600));
  });
  it('tronque le fichier courant autour du curseur au-delà du budget', () => {
    const r = buildContext(input({ activeText: big, cursorLine: 5000 }), { file: true, selection: false, errors: false, preamble: false, kb: false }, 4096, 0);
    const f = r.parts[0];
    expect(f.truncatedNote).toMatch(/^tronqué, .* lignes sur 9\u202f?.?800$/);
    expect(f.chip.fromLine! <= 5000 && f.chip.toLine! >= 5000).toBe(true);
    expect(truncateAround('a\nb\nc', 2, 100).text).toBe('a\nb\nc');
  });
  it('erreurs avec lignes autour', () => {
    const d = { id: '1', severity: 'error', code: 'undefinedControlSequence', file: { rel: 'a.tex', abs: '' }, line: 3, endLine: null, message: 'Undefined control sequence.', detail: null, command: '\\foo', package: null, logLine: 1, raw: 'l.3 \\foo', source: 'latex' } as Diagnostic;
    const r = buildContext(input({ errors: [d], fileText: () => '1\n2\n3\n4\n5' }), { file: false, selection: false, errors: true, preamble: false, kb: false }, 16384, 0);
    expect(r.parts[0].chip.label).toBe('Erreur l.3');
    expect(r.parts[0].text).toContain('   3 > 3');
  });
  it('mentions @', () => {
    expect(parseMentions('voir @sélection et @erreurs dans @intro.tex', ['sections/intro.tex'])).toEqual({ selection: true, errors: true, preamble: false, files: ['sections/intro.tex'] });
  });
});

describe('prompt système (AI-10, instantané versionné)', () => {
  it('reste stable', () => {
    expect(PROMPT_VERSION).toBe(2);
    expect(SYSTEM_PROMPT).toMatchSnapshot();
    const m = buildMessages([], 'Bonjour', []);
    expect(m[0].role).toBe('system');
    expect(m[1]).toEqual({ role: 'user', content: 'Bonjour' });
  });
});

describe('historique borné par num_ctx (M-2)', () => {
  const msg = (role: 'user' | 'assistant', n: number, chars = 3500): ChatMessage => ({ role, content: `${n}`.padEnd(chars, 'x') });
  // 3500 caractères ≈ 1000 jetons par message.
  const hist = [msg('user', 1), msg('assistant', 1), msg('user', 2), msg('assistant', 2), msg('user', 3), msg('assistant', 3)];
  it('garde tout quand ça tient', () => {
    const r = fitHistory(hist, 'question', 32768);
    expect(r).toEqual({ history: hist, dropped: 0 });
  });
  it('retire les échanges les plus anciens, par paires', () => {
    // Réserve ≈ 572 + système ≈ 180 + question ≈ 7 : il reste ~3300 jetons ; un échange en coûte ~2000.
    // Garder 3 messages couperait une paire : seul le dernier échange est conservé.
    const r = fitHistory(hist, 'question', 4096);
    expect(r.dropped).toBe(4);
    expect(r.history).toEqual(hist.slice(4));
    expect(r.history[0].role).toBe('user');
  });
  it('compte le contexte joint au dernier message', () => {
    const r = fitHistory(hist, 'q'.padEnd(3500 * 2, 'q'), 6144);
    expect(r.history).toEqual(hist.slice(4));
    const all = fitHistory(hist, 'q'.padEnd(3500 * 10, 'q'), 6144);
    expect(all).toEqual({ history: [], dropped: 6 });
  });
  it('garde ensemble un échange dont la réponse a été filtrée', () => {
    const h = [msg('user', 1, 7000), msg('user', 2), msg('assistant', 2), msg('assistant', 22, 10)];
    const r = fitHistory(h, 'question', 4096);
    expect(r.history).toEqual(h.slice(1));
    expect(buildMessages(r.history, 'question', []).map((m) => m.role)).toEqual(['system', 'user', 'assistant', 'assistant', 'user']);
  });
});

describe('repliement (ED-02)', () => {
  const doc = '\\section{A}\ntexte\n\\begin{itemize}\n\\item x\n\\end{itemize}\n\\subsection{B}\ny\n\\section{C}\nz\n%BEGIN_FOLD\nq\n%END_FOLD';
  const s = EditorState.create({ doc });
  const range = (line: number) => latexFoldRange(s, s.doc.line(line).from);
  it('section jusqu\'à la suivante de niveau inférieur ou égal', () => {
    const r = range(1)!;
    expect(s.doc.lineAt(r.to).number).toBe(7);
  });
  it('environnement et marqueurs', () => {
    expect(s.doc.lineAt(range(3)!.to).number).toBe(4);
    expect(range(10)).not.toBeNull();
  });
});

describe('étendue des diagnostics (ED-12)', () => {
  it('commande fautive si trouvée, sinon la ligne', () => {
    const t = Text.of(['x', '  du \\foo{a} ici']);
    const d = { line: 2, command: '\\foo', code: 'undefinedControlSequence', message: '' } as Diagnostic;
    const r = diagnosticRange(t, d)!;
    expect(t.sliceString(r.from, r.to)).toBe('\\foo{a}');
    const r2 = diagnosticRange(t, { ...d, command: null, code: 'other' })!;
    expect(t.sliceString(r2.from, r2.to)).toBe('du \\foo{a} ici');
  });
});

describe('terminal (TRM-06, TRM-07)', () => {
  it('liens fichier.tex:42', () => {
    const l = findFileLinks('./sections/a.tex:42:7: Undefined, voir "Mémoire 2026/chap 1.tex":3');
    expect(l.map((x) => [x.path, x.line, x.column])).toEqual([['./sections/a.tex', 42, 7], ['Mémoire 2026/chap 1.tex', 3, null]]);
    expect(toProjectRel('C:\\p\\sections\\a.tex', 'C:\\p')).toBe('sections/a.tex');
    expect(toProjectRel('../x.tex', 'C:\\p')).toBeNull();
  });
  it('liste blanche, copier/coller', () => {
    const k = (o: Partial<KeyboardEvent>) => ({ type: 'keydown', ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, code: '', key: '', ...o }) as KeyboardEvent;
    expect(classifyTermKey(k({ code: 'KeyC', ctrlKey: true }), true)).toBe('copy');
    expect(classifyTermKey(k({ code: 'KeyC', ctrlKey: true }), false)).toBe('pass');
    expect(classifyTermKey(k({ code: 'F5' }), false)).toBe('app');
    expect(classifyTermKey(k({ code: 'Escape' }), false)).toBe('pass');
    expect(classifyTermKey(k({ code: 'KeyR', ctrlKey: true }), false)).toBe('pass');
    expect(classifyTermKey(k({ code: 'Tab', shiftKey: true }), false)).toBe('pass');
  });
});

describe('Problèmes (LOG-08)', () => {
  const mk = (id: string, sev: Diagnostic['severity'], rel: string, line: number) => ({ id, severity: sev, file: { rel, abs: '' }, line, code: 'other', message: id } as Diagnostic);
  const list = [mk('c', 'warning', 'b.tex', 5), mk('a', 'error', 'a.tex', 10), mk('b', 'badbox', 'a.tex', 2)];
  it('tri par fichier puis ligne, filtres', () => {
    const v = visibleProblems({ list, filters: { error: true, warning: true, badbox: false }, text: '', selectedId: null, collapsed: {} });
    expect(v.map((d) => d.id)).toEqual(['a', 'c']);
  });
  it('F4 depuis la position du curseur ; erreurs seulement', () => {
    const sorted = visibleProblems({ list, filters: { error: true, warning: true, badbox: true }, text: '', selectedId: null, collapsed: {} });
    expect(stepProblem(sorted, 1, { rel: 'a.tex', line: 3 }, null)?.id).toBe('a');
    expect(stepProblem(sorted, -1, { rel: 'a.tex', line: 3 }, null)?.id).toBe('b');
    expect(stepProblem(sorted, 1, null, null, 'error')?.id).toBe('a');
  });
});

describe('formats français', () => {
  it('durées, jetons, pluriels', () => {
    expect(fmtDuration(1800)).toBe('1,8 s');
    expect(fmtDuration(640)).toBe('640 ms');
    expect(fmtK(6100)).toBe('6,1 k');
    expect(fmtK(16000)).toBe('16 k');
    expect(plural(2, 'erreur')).toBe('2 erreurs');
  });
});
