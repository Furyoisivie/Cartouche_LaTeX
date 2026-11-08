// SPDX-License-Identifier: GPL-3.0-or-later
// Point d'entrée : polices, styles, bootstrap IPC, abonnements aux événements, répartiteur clavier, mesure
// firstPaint, affichage de la fenêtre après le premier rendu (4.5).
import '@fontsource/ibm-plex-sans/latin-400.css';
import '@fontsource/ibm-plex-sans/latin-ext-400.css';
import '@fontsource/ibm-plex-sans/latin-500.css';
import '@fontsource/ibm-plex-sans/latin-ext-500.css';
import '@fontsource/ibm-plex-sans/latin-600.css';
import '@fontsource/ibm-plex-sans/latin-ext-600.css';
import '@fontsource/ibm-plex-sans/latin-400-italic.css';
import '@fontsource/ibm-plex-sans-condensed/latin-500.css';
import '@fontsource/ibm-plex-sans-condensed/latin-ext-500.css';
import '@fontsource/ibm-plex-sans-condensed/latin-600.css';
import '@fontsource/ibm-plex-sans-condensed/latin-ext-600.css';
import '@fontsource/ibm-plex-mono/latin-400.css';
import '@fontsource/ibm-plex-mono/latin-ext-400.css';
import '@fontsource/ibm-plex-mono/latin-500.css';
import '@fontsource/ibm-plex-mono/latin-400-italic.css';
import './styles/tokens.css';
import './styles/layout.css';
import './styles/base.css';
import './styles/components.css';
import './styles/editor.css';
import './styles/pdf.css';
import './styles/terminal.css';

import { render } from 'solid-js/web';
import { createEffect, createRoot, on } from 'solid-js';
import { App } from './App';
import * as ipc from './ipc/commands';
import * as ev from './ipc/events';
import { backend } from './ipc/transport';
import { setApp, app } from './state/app';
import { applySnapshot, S, settings } from './state/settings';
import { upsertNotification } from './state/notifications';
import { onWindowResize } from './state/layout';
import { setOutline, setProjectInfo, setRoot, project } from './state/project';
import { applyChanges } from './state/files';
import {
  activeRel, bufferText, editors, handleFsChanges, onFocusChangeAutoSave, reconfigureAll, setAllDiagnostics, setEditorHooks,
  openFile, viewFor, activeView,
} from './state/editors';
import { dispatchCompile } from './state/compile';
import { byFile } from './state/diagnostics';
import { setPdf } from './state/pdf';
import { onPullDone, onPullProgress, refreshStatus, setStatus } from './state/assistant';
import { activeProfileId } from './state/terminal';
import { installDispatcher, setBindings, computeBindings } from './keyboard/dispatcher';
import { detectLayoutMap, useStaticLayout } from './keyboard/labels';
import { registerDynamicScope } from './keyboard/scopes';
import { registerAllCommands } from './commands';
import { followCursor, onCompileFinished, onDocTyped, onFileSaved, onPowerChanged } from './commands/compile';
import { handleDrop, openProject, scheduleWorkspaceSave } from './commands/file';
import { installCloseGuard } from './commands/lifecycle';
import { noteActiveEditor, explain, fixWithAi } from './commands/ai';
import { effectiveTheme } from './commands/view';
import { setCompletionProviders } from './editor/cm/completion';
import { setDiagnosticActions, setScrollMarkSource } from './editor/cm/diagnostics';
import { setSyncClickHandler } from './editor/cm/syncClick';
import { agentLinesField } from './editor/cm/agentGutter';
import { forEachDiagnostic } from '@codemirror/lint';
import { completionStatus } from '@codemirror/autocomplete';
import { hasDiff } from './editor/diff/DiffController';
import { fileList } from './state/files';
import { outlineLabels } from './state/project';
import { ignoreDiagnostic } from './state/editors';
import { showBottom } from './state/layout';
import { problems, setProblems } from './state/diagnostics';
import { syncForward } from './commands/compile';
import { mark, observeLongTasks, setMetricsSender } from './util/perf';
import { reattachSessions } from './commands/terminal';

mark('jsStart');
observeLongTasks();

// ------------------------------------------------------------------ apparence (UI-06, UI-08, densité, échelle)
function applyAppearance() {
  const root = document.documentElement;
  const t = S('appearance.theme');
  if (t === 'light' || t === 'dark') root.dataset.theme = t;
  else delete root.dataset.theme;
  root.dataset.density = S('appearance.density');
  const scale = S('appearance.uiScale');
  root.style.zoom = scale ? String(scale) : '';
  root.style.setProperty('--ed-font', `"${S('editor.fontFamily')}", "IBM Plex Mono", "Cascadia Mono", Consolas, monospace`);
  root.style.setProperty('--ed-font-size', `${S('editor.fontSize')}px`);
  root.style.setProperty('--ed-line-height', String(S('editor.lineHeight')));
  root.style.setProperty('--ed-ligatures', S('editor.ligatures') ? 'normal' : 'none');
  const rm = S('appearance.reduceMotion');
  root.dataset.reduceMotion = rm === 'on' ? 'on' : rm === 'off' ? 'off' : '';
}

// ------------------------------------------------------------------ liaisons éditeur
function wireEditor() {
  setEditorHooks({
    onActiveChanged: (rel) => {
      noteActiveEditor(rel);
      if (project.info) ipc.projectSetActiveFile({ rel }).then(setRoot).catch(() => undefined);
      scheduleWorkspaceSave();
    },
    onCursor: () => {
      followCursor();
      scheduleWorkspaceSave();
    },
    onSaved: (rel) => onFileSaved(rel),
    onDocChanged: () => onDocTyped(),
    activeTerminalProfile: () => activeProfileId(),
  });
  setSyncClickHandler((_v, line) => void syncForward({ line }));
  setCompletionProviders({
    labels: () => outlineLabels().map((l) => l.label),
    bibKeys: () => bibKeysCache,
    files: (kind) => fileList().filter((f) => (kind === 'tex' ? f.role === 'tex' : kind === 'image' ? f.role === 'image' || f.role === 'pdf' : true)).map((f) => f.rel),
  });
  setDiagnosticActions({
    explain: (d) => void explain(d),
    fix: (d) => void fixWithAi(d),
    ignore: (d) => ignoreDiagnostic(d),
    showLog: (d) => { setProblems('selectedId', d.id); showBottom('log'); },
  });
  setScrollMarkSource((state) => {
    const marks: { line: number; cls: 'err' | 'warn' | 'info' | 'agent' }[] = [];
    forEachDiagnostic(state, (d, from) => marks.push({ line: state.doc.lineAt(from).number, cls: d.severity === 'error' ? 'err' : d.severity === 'warning' ? 'warn' : 'info' }));
    const ag = state.field(agentLinesField, false);
    if (ag) {
      const it = ag.iter();
      while (it.value) { marks.push({ line: state.doc.lineAt(it.from).number, cls: 'agent' }); it.next(); }
    }
    return marks;
  });
  registerDynamicScope('diff', () => hasDiff(activeView()));
  registerDynamicScope('completion', () => {
    const v = activeView();
    return !!v && completionStatus(v.state) === 'active';
  });
}

/** Clés .bib du projet (ED-11) : analyse simple des `@type{clé,` des fichiers .bib, côté frontend. */
let bibKeysCache: string[] = [];
async function refreshBibKeys() {
  const keys = new Set<string>();
  for (const f of fileList().filter((x) => x.role === 'bib')) {
    try {
      const text = bufferText(f.rel) ?? (await ipc.fsReadFile({ rel: f.rel })).text;
      for (const m of text.matchAll(/@\w+\s*\{\s*([^,\s]+)\s*,/g)) if (!/^(string|comment|preamble)$/i.test(m[1])) keys.add(m[1]);
    } catch {
      /* fichier illisible */
    }
  }
  bibKeysCache = [...keys].sort();
}

// ------------------------------------------------------------------ événements du cœur
async function subscribe() {
  await ev.onAppNotify((n) => upsertNotification(n));
  await ev.onAppOpenRequest((r) => { if (r.paths[0]) void openProject(r.paths[0], { askIfOpen: true }); });
  await ev.onPowerChanged((p) => onPowerChanged(p.powerSaver));
  await ev.onSettingsChanged((s) => applySnapshot(s));
  await ev.onProjectRootChanged((r) => setRoot(r));
  await ev.onProjectOutline((o) => setOutline(o));
  await ev.onProjectTrustChanged((p) => setProjectInfo(p));
  await ev.onFsChanged((e) => {
    applyChanges(e.changes);
    void handleFsChanges(e.changes);
    if (e.changes.some((c) => c.rel.endsWith('.bib'))) void refreshBibKeys();
  });
  await ev.onCompileStarted((e) => dispatchCompile({ type: 'started', ev: e }));
  await ev.onCompileProgress((e) => dispatchCompile({ type: 'progress', ev: e }));
  await ev.onCompileOutput((e) => dispatchCompile({ type: 'output', ev: e }));
  await ev.onCompilePackageInstall((e) => dispatchCompile({ type: 'package', ev: e }));
  await ev.onCompileFinished((r) => {
    dispatchCompile({ type: 'finished', ev: r });
    mark('compileFinished');
    if (r.status !== 'cancelled') {
      setAllDiagnostics(byFile(r.diagnostics));
      onCompileFinished(r.diagnostics, r.status, !!r.pdf);
    }
    if (r.pdf) setPdf('doc', r.pdf);
  });
  await ev.onOllamaStatus((s) => setStatus(s));
  await ev.onOllamaPullProgress((p) => onPullProgress(p));
  await ev.onOllamaPullDone((p) => {
    onPullDone(p.pullId);
    if (!p.ok && p.error && p.error.code !== 'cancelled') upsertNotification({ id: 'pull-' + p.pullId, level: 'error', source: 'ollama', message: `Téléchargement de ${p.model} : ${p.error.message}`, detail: null, actions: [], sticky: false, progress: null });
    if (p.ok) upsertNotification({ id: 'pull-' + p.pullId, level: 'success', source: 'ollama', message: `${p.model} téléchargé.`, detail: null, actions: [], sticky: false, progress: null });
  });
}

// ------------------------------------------------------------------ démarrage
async function start() {
  registerAllCommands();
  installDispatcher();
  wireEditor();
  window.addEventListener('resize', onWindowResize);
  window.addEventListener('blur', () => onFocusChangeAutoSave());
  const b = await backend();
  setMetricsSender((marks) => ipc.appMetricsReport({ marks }));
  await subscribe();

  const boot = await ipc.appBootstrap();
  setApp({ info: boot.app, keybindings: boot.keybindings });
  applySnapshot(boot.settings);
  applyAppearance();

  // Libellés clavier (KEY-03) : getLayoutMap, sinon sys_keyboard_layout, sinon réglage
  const lay = S('keyboard.layout');
  if (lay !== 'auto') useStaticLayout(lay);
  else if (!(await detectLayoutMap())) {
    const k = await ipc.sysKeyboardLayout().catch(() => null);
    useStaticLayout(k?.family ?? 'qwertyUs');
  }
  setBindings(computeBindings(boot.keybindings.profile, boot.keybindings.overrides, S('keyboard.keepTexstudioFormatting')));

  // Réactions aux réglages
  createRoot(() => {
    createEffect(on(() => [settings.effective['appearance.theme'], settings.effective['appearance.density'], settings.effective['appearance.uiScale'], settings.effective['editor.fontFamily'], settings.effective['editor.fontSize'], settings.effective['editor.lineHeight'], settings.effective['editor.ligatures'], settings.effective['appearance.reduceMotion']], applyAppearance, { defer: true }));
    createEffect(on(() => [settings.effective['editor.wordWrap'], settings.effective['editor.tabSize'], settings.effective['editor.insertSpaces']], () => reconfigureAll(), { defer: true }));
    createEffect(on(() => [settings.effective['keyboard.profile'], settings.effective['keyboard.keepTexstudioFormatting']], () =>
      setBindings(computeBindings(S('keyboard.profile'), app.keybindings.overrides, S('keyboard.keepTexstudioFormatting'))), { defer: true }));
    createEffect(on(() => settings.effective['keyboard.layout'], async (l) => {
      if (l !== 'auto') useStaticLayout(l);
      else if (!(await detectLayoutMap())) useStaticLayout((await ipc.sysKeyboardLayout().catch(() => null))?.family ?? 'qwertyUs');
    }, { defer: true }));
    createEffect(on(() => settings.effective['ai.enabled'], (en) => { if (en) void refreshStatus(true); }, { defer: true }));
    // Thème système : recalcul de la palette xterm
    createEffect(on(effectiveTheme, () => document.documentElement.dispatchEvent(new CustomEvent('themechange')), { defer: true }));
  });
  window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => applyAppearance());

  // Rendu
  const root = document.getElementById('root')!;
  render(() => <App />, root);
  requestAnimationFrame(() => {
    mark('firstPaint');
    void b.window.show();
  });

  await installCloseGuard().catch(() => undefined);
  if (b.kind === 'tauri') {
    const { getCurrentWebview } = await import('@tauri-apps/api/webview');
    void getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type === 'drop') void handleDrop(e.payload.paths);
    });
  }

  if (S('ai.enabled')) void refreshStatus(true);
  // Rapport d'environnement (en cache côté cœur) : état "Aucune distribution TeX" du volet PDF (TEX-08)
  void ipc.envDetect({ force: false }).then((r) => setApp({ env: r, hardware: r.hardware })).catch(() => undefined);
  if (boot.firstRun || !S('onboarding.completed')) {
    setApp('screen', 'onboarding');
    return;
  }
  const req = boot.openRequest[0] ?? null;
  if (req) {
    const ok = await openProject(req);
    if (ok) {
      await reattachSessions().catch(() => undefined);
      void refreshBibKeys();
      editorInteractive();
      return;
    }
  }
  setApp('screen', 'welcome');
}

/** Marque editorInteractive : première transaction traitée après montage de l'éditeur (PERF-01). */
function editorInteractive() {
  const tick = () => {
    const r = activeRel();
    const v = r ? viewFor(r) : null;
    if (v) {
      v.dispatch({});
      requestAnimationFrame(() => mark('editorInteractive'));
    } else setTimeout(tick, 16);
  };
  tick();
}

void editors;
void openFile;
void problems;
start().catch((e) => {
  console.error(e);
  document.getElementById('root')!.innerHTML = `<div class="fatal"><p>Démarrage impossible : ${String(e?.message ?? e)}</p></div>`;
  void backend().then((b) => b.window.show());
});
