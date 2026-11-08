// SPDX-License-Identifier: GPL-3.0-or-later
// Flux de compilation côté interface (CMP-03 à CMP-09, CMP-16), Problèmes et navigation F4 (LOG-08),
// SyncTeX avant et inverse (SYN-07 à SYN-10).
import * as ipc from '../ipc/commands';
import type { CompileKind, CompileTrigger, Diagnostic, IpcError, RecipeId, SyncForwardResult } from '../ipc/types';
import { registerCommands } from '../palette/commandRegistry';
import { compile as cstate, dispatchCompile, isCompiling } from '../state/compile';
import { problems, setProblems, stepProblem, visibleProblems } from '../state/diagnostics';
import { activeRel, activeView, cursor, editors, openFile, saveAll, saveFile, viewFor, revealPos } from '../state/editors';
import { notify, statusMessage } from '../state/notifications';
import { isOpen, project, rootRel } from '../state/project';
import { pdf, pdfController } from '../state/pdf';
import { S, setSetting } from '../state/settings';
import { layout, setDockTab, showBottom, setLayout } from '../state/layout';
import { flashLine } from '../editor/cm/syncClick';
import { mark } from '../util/perf';
import { debounce } from '../util/debounce';
import { isCompilable } from '../util/paths';
import { basename } from '../util/text';
import { reduceMotion } from './view';

let followAfterBuild = false;

/** F5 / F6 / F8 / Nettoyer. */
export async function compile(kind: CompileKind = 'build', trigger: CompileTrigger = 'manual', recipe?: RecipeId): Promise<void> {
  if (!isOpen()) return;
  if (!rootRel()) {
    notify('warning', 'Aucun document racine : choisissez le fichier à compiler.', {
      actions: [{ id: 'root', label: 'Définir le fichier actif comme racine', run: () => import('../state/project').then((m) => m.chooseRoot(activeRel())) }],
    });
    return;
  }
  // Retour visuel immédiat (CMP-05), avant même l'enregistrement.
  dispatchCompile({ type: 'request', trigger, atMs: Date.now() });
  mark('compileRequested');
  if ((trigger === 'manual' || trigger === 'manualNoView') && S('compile.saveAllBeforeBuild')) {
    suppressSaveCompile = true;
    const ok = await saveAll();
    suppressSaveCompile = false;
    if (!ok) {
      // Un conflit annule la compilation (CMP-04) : le bandeau du fichier est affiché.
      dispatchCompile({ type: 'requestFailed' });
      const conflicted = Object.values(editors.meta).find((m) => m.disk === 'conflict');
      if (conflicted) {
        statusMessage(`Compilation annulée : ${basename(conflicted.rel)} a été modifié sur le disque.`);
        void openFile(conflicted.rel);
      }
      return;
    }
  }
  followAfterBuild = trigger === 'manual' && S('pdf.followCursor');
  try {
    const ack = await ipc.compileStart({ kind, trigger, recipe: recipe ?? null, rootRel: null });
    dispatchCompile({ type: 'ack', state: ack.state });
  } catch (e) {
    dispatchCompile({ type: 'requestFailed' });
    const err = e as IpcError;
    notify(err.code === 'unavailable' ? 'warning' : 'error', err.message);
  }
}

export async function cancelCompile(): Promise<boolean> {
  if (!isCompiling()) return false;
  try {
    await ipc.compileCancel();
  } catch {
    /* rien à annuler */
  }
  return true;
}

// ---- Compilation automatique
let suppressSaveCompile = false;
const saveBatch = new Set<string>();
const flushSaveCompile = debounce(() => {
  const any = [...saveBatch].some(isCompilable);
  saveBatch.clear();
  if (any && S('compile.autoMode') !== 'off') void compile('build', 'save');
}, 250);
/** Appelé après chaque enregistrement réussi (CMP-08) : regroupe les enregistrements de la même seconde. */
export function onFileSaved(rel: string): void {
  if (suppressSaveCompile) return;
  if (S('compile.autoMode') === 'off') return;
  saveBatch.add(rel);
  flushSaveCompile();
}

/** Mode `idle` (CMP-09) : après `compile.debounceMs` sans frappe, enregistre le tampon actif puis compile. */
const idleCompile = debounce(async () => {
  if (S('compile.autoMode') !== 'idle' || powerSaverFallback) return;
  const rel = activeRel();
  if (!rel || !editors.meta[rel]?.dirty || editors.meta[rel]?.autoSaveSuspended || editors.meta[rel]?.diff) return;
  suppressSaveCompile = true;
  const ok = await saveFile(rel);
  suppressSaveCompile = false;
  if (ok) void compile('build', 'idle');
}, 900);
export function onDocTyped(): void {
  if (S('compile.autoMode') !== 'idle' || powerSaverFallback) return;
  idleCompile.cancel();
  setTimeout(() => idleCompile(), Math.max(0, S('compile.debounceMs') - 900));
}
let powerSaverFallback = false;
export function onPowerChanged(powerSaver: boolean): void {
  if (S('performance.preset') !== 'portable') return;
  if (powerSaver && S('compile.autoMode') === 'idle' && !powerSaverFallback) {
    powerSaverFallback = true;
    notify('info', "Économiseur d'énergie actif : compilation à l'enregistrement en attendant.");
  } else if (!powerSaver && powerSaverFallback) {
    powerSaverFallback = false;
    notify('info', 'Compilation après une pause de frappe rétablie.');
  }
}
export const autoModeEffective = () => (powerSaverFallback && S('compile.autoMode') === 'idle' ? 'onSave' : S('compile.autoMode'));

/** Après compile://finished : Problèmes, ouverture du panneau, suivi SyncTeX. */
export function onCompileFinished(diags: Diagnostic[], status: string, hadPdf: boolean): void {
  setProblems('list', diags);
  const failed = status === 'failure' || status === 'stalled' || status === 'spawnError';
  const reveal = S('compile.revealProblems');
  if (failed && diags.some((d) => d.severity === 'error')) {
    if (reveal === 'always' || (reveal === 'ifClosed' && !layout.bottomOpen)) showBottom('problems');
    else if (reveal === 'ifClosed' && layout.bottomOpen && layout.bottomTab !== 'terminal') setLayout('bottomTab', 'problems');
  }
  if (status === 'stalled') notify('warning', 'latexmk attend une entrée (fichier manquant ?). Compilation arrêtée après 30 s sans sortie.', {
    actions: [{ id: 'log', label: 'Journal', run: () => showBottom('log') }, { id: 'again', label: 'Recompiler', run: () => void compile() }],
  });
  if (status === 'spawnError') notify('error', cstate.last?.message ?? 'La compilation n\'a pas pu démarrer.');
  if (hadPdf && followAfterBuild) {
    followAfterBuild = false;
    setTimeout(() => void syncForward({ silent: true }), 200);
  }
}

// ---- Navigation dans les problèmes (F4, Shift+F4, Ctrl+Shift+Bas/Haut)
export async function gotoProblem(d: Diagnostic, opts: { focus?: boolean; tooltip?: boolean } = {}): Promise<void> {
  setProblems('selectedId', d.id);
  if (!d.file?.rel || !d.line) {
    showBottom('log');
    return;
  }
  const view = await openFile(d.file.rel, { line: d.line, focus: opts.focus !== false });
  if (view && opts.tooltip !== false) {
    // Ouvre l'infobulle du diagnostic (ED-13) en survolant virtuellement le début de la plage.
    requestAnimationFrame(() => openDiagnosticTooltip(view));
  }
}
export function openDiagnosticTooltip(view: import('@codemirror/view').EditorView): boolean {
  const pos = view.state.selection.main.head;
  const coords = view.coordsAtPos(pos);
  const el = view.dom.querySelector('.cm-lintRange');
  void el;
  if (!coords) return false;
  // CodeMirror affiche l'infobulle de lint au survol : on simule un mouvement de souris sur la ligne.
  const line = view.state.doc.lineAt(pos);
  const lineEl = view.domAtPos(line.from + Math.min(line.length, Math.max(0, line.text.search(/\S/)) + 1));
  const target = (lineEl.node.nodeType === 3 ? lineEl.node.parentElement : lineEl.node) as HTMLElement | null;
  const range = target?.closest('.cm-line')?.querySelector('.cm-lintRange') as HTMLElement | null;
  const r = (range ?? target)?.getBoundingClientRect();
  if (!r) return false;
  const ev = new MouseEvent('mousemove', { clientX: r.left + 4, clientY: r.top + r.height / 2, bubbles: true });
  (range ?? target)!.dispatchEvent(ev);
  return true;
}

function stepAndGo(dir: 1 | -1, only?: 'error'): boolean {
  const list = visibleProblems(problems, new Set(editors.ignored));
  if (!list.length) {
    statusMessage('Aucun problème.');
    return true;
  }
  const rel = activeRel();
  const from = rel ? { rel, line: cursor().line } : null;
  const d = stepProblem(list, dir, from, problems.selectedId, only);
  if (d) void gotoProblem(d);
  return true;
}

// ---- SyncTeX
export async function syncForward(opts: { silent?: boolean; rel?: string; line?: number } = {}): Promise<void> {
  const rel = opts.rel ?? activeRel();
  if (!rel) return;
  const line = opts.line ?? cursor().line;
  const t0 = performance.now();
  let res: SyncForwardResult;
  try {
    res = await ipc.synctexForward({ rel, line, column: null });
  } catch (e) {
    if (!opts.silent) statusMessage((e as IpcError).code === 'unavailable' ? 'SyncTeX indisponible : compilez avec -synctex=1 (la recette par défaut le fait).' : (e as IpcError).message);
    return;
  }
  mark('synctexForward');
  void (performance.now() - t0);
  if (!res.rects.length) {
    if (!opts.silent) statusMessage(`Pas de correspondance dans le PDF pour la ligne ${line}`);
    return;
  }
  if (layout.dockTab !== 'pdf') setDockTab('pdf');
  const ctl = pdfController();
  if (ctl) ctl.showRects(res.rects, `${basename(rel)}:${line}`, { silent: opts.silent });
}

export async function syncInverse(buildId: string, page: number, x: number, y: number, wordHint: string | null, retry = true): Promise<void> {
  try {
    const r = await ipc.synctexInverse({ buildId, page, x, y, wordHint });
    if (!r) return statusMessage('Pas de correspondance dans le source pour ce point.');
    if (!r.file.rel) return statusMessage(`Le source est hors du projet : ${r.file.abs}`);
    const view = await openFile(r.file.rel, { line: r.line, center: true });
    if (!view) return;
    // Mot retrouvé dans la ligne (SYN-03)
    const ln = view.state.doc.line(Math.min(r.line, view.state.doc.lines));
    let col = r.column ?? -1;
    if (col < 0 && wordHint) {
      const i = ln.text.indexOf(wordHint);
      if (i >= 0) col = i;
    }
    revealPos(view, r.line, Math.max(0, col), col >= 0 && wordHint ? wordHint.length : 0, true);
    flashLine(view, r.line, S('synctex.markerMs'), reduceMotion());
    view.focus();
  } catch (e) {
    const err = e as IpcError;
    if (err.code === 'stale' && retry && pdf.doc) {
      // SYN-11 : le document a changé, on refait la requête avec le nouvel index.
      return syncInverse(pdf.doc.buildId, page, x, y, wordHint, false);
    }
    statusMessage(err.message);
  }
}

/** "Suivre le curseur" (SYN-10), debounce 250 ms, avec désactivation si la latence médiane dépasse 30 ms. */
let followSamples: number[] = [];
export const followCursor = debounce(async () => {
  if (!S('pdf.followCursor') || !pdf.doc || isCompiling()) return;
  const t0 = performance.now();
  await syncForward({ silent: true });
  followSamples.push(performance.now() - t0);
  if (followSamples.length >= 20) {
    const st = await ipc.synctexStatus().catch(() => null);
    const med = st?.medianQueryMs ?? [...followSamples].sort((a, b) => a - b)[10];
    followSamples = [];
    if (med > 30) {
      void setSetting('pdf.followCursor', false);
      notify('warning', `Suivre le curseur désactivé : SyncTeX répond en ${Math.round(med)} ms en médiane (plus de 30 ms).`);
    }
  }
}, 250);

export function registerCompileCommands(): void {
  const noProject = () => (isOpen() ? null : 'Aucun projet ouvert');
  const noRoot = () => (!isOpen() ? 'Aucun projet ouvert' : rootRel() ? null : 'Aucun document racine');
  const noPdf = () => (pdf.doc ? null : 'Aucun PDF');
  registerCommands([
    { id: 'compile.build', title: 'Compiler et afficher', category: 'Compiler', run: () => void compile('build', 'manual'), disabled: noRoot },
    { id: 'compile.buildNoView', title: 'Compiler sans afficher', category: 'Compiler', run: () => void compile('build', 'manualNoView'), disabled: noRoot },
    { id: 'compile.bibliography', title: 'Lancer la bibliographie (biber ou bibtex)', category: 'Compiler', run: () => void compile('bibliography', 'manual'), disabled: noRoot },
    { id: 'compile.clean', title: 'Nettoyer les fichiers auxiliaires', category: 'Compiler', run: () => void compile('clean', 'manual'), disabled: noRoot },
    { id: 'compile.cancel', title: 'Arrêter la compilation', category: 'Compiler', run: () => (isCompiling() ? void cancelCompile() : false), disabled: () => (isCompiling() ? null : 'Aucune compilation en cours') },
    {
      id: 'compile.toggleAuto', title: 'Basculer la compilation automatique', category: 'Compiler',
      run: () => void setSetting('compile.autoMode', S('compile.autoMode') === 'off' ? 'onSave' : 'off'),
    },
    { id: 'compile.autoOnSave', title: "Compilation automatique : à l'enregistrement", category: 'Compiler', run: () => void setSetting('compile.autoMode', 'onSave') },
    { id: 'compile.autoIdle', title: 'Compilation automatique : après une pause de frappe, enregistre automatiquement', category: 'Compiler', run: () => void setSetting('compile.autoMode', 'idle') },
    { id: 'compile.autoOff', title: 'Compilation automatique : désactivée', category: 'Compiler', run: () => void setSetting('compile.autoMode', 'off') },
    { id: 'problems.next', title: 'Problème suivant', category: 'Problèmes', run: () => stepAndGo(1), disabled: noProject },
    { id: 'problems.prev', title: 'Problème précédent', category: 'Problèmes', run: () => stepAndGo(-1), disabled: noProject },
    { id: 'problems.nextError', title: 'Erreur suivante', category: 'Problèmes', run: () => stepAndGo(1, 'error'), disabled: noProject },
    { id: 'problems.prevError', title: 'Erreur précédente', category: 'Problèmes', run: () => stepAndGo(-1, 'error'), disabled: noProject },
    { id: 'synctex.forward', title: 'SyncTeX : aller dans le PDF à la position du curseur', category: 'SyncTeX', run: () => void syncForward(), disabled: () => (activeRel() ? noPdf() : 'Aucun fichier actif') },
    {
      id: 'synctex.toggleFollow', title: 'SyncTeX : suivre le curseur', category: 'SyncTeX',
      run: () => void setSetting('pdf.followCursor', !S('pdf.followCursor')),
    },
    {
      id: 'ai.quickFix', title: 'Correction rapide (infobulle du diagnostic)', category: 'IA',
      run: () => { const v = activeView(); return v ? openDiagnosticTooltip(v) : false; },
    },
  ]);
  void viewFor;
  void project;
}
