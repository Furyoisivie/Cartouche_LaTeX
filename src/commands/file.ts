// SPDX-License-Identifier: GPL-3.0-or-later
// Fichier et projet : ouverture (dialogue, dépôt, récents), enregistrement, nouveau document, session.
import * as ipc from '../ipc/commands';
import type { IpcError } from '../ipc/types';
import { registerCommands } from '../palette/commandRegistry';
import { app, setApp } from '../state/app';
import {
  closeTab, confirmCloseAll, editorsSnapshot, editors, openFile, reopenClosed, resetEditors, restoreEditors, saveActive,
  saveAll, saveFile, activeRel, activeGroup, openSpecialTab, SETTINGS_TAB,
} from '../state/editors';
import { applyChanges, loadSnapshot } from '../state/files';
import { notify } from '../state/notifications';
import { isOpen, project, setOpening, setOutline, setProjectInfo, setRecent, rootRel } from '../state/project';
import { layoutSnapshot, restoreLayout } from '../state/layout';
import { hydrateCompile, resetCompile, setRecipes } from '../state/compile';
import { setPdf } from '../state/pdf';
import { S } from '../state/settings';
import { mark } from '../util/perf';
import { debounce } from '../util/debounce';
import { ask, promptDialog } from '../components/Dialog';
import { isMock } from '../ipc/transport';

async function dialogOpen(opts: { directory: boolean; filters?: { name: string; extensions: string[] }[] }): Promise<string | null> {
  if (isMock()) {
    return promptDialog(
      opts.directory ? 'Ouvrir un dossier' : 'Ouvrir un fichier',
      'Backend simulé : saisissez un chemin (le sélecteur natif de Windows s\'ouvre dans l\'application réelle).',
      'C:\\Users\\iker\\Documents\\axe-lineaire',
    );
  }
  const d = await import('@tauri-apps/plugin-dialog');
  const r = await d.open({ directory: opts.directory, multiple: false, filters: opts.filters });
  return typeof r === 'string' ? r : null;
}

export async function openProject(path: string, opts: { askIfOpen?: boolean } = {}): Promise<boolean> {
  if (isOpen() && opts.askIfOpen) {
    const r = await ask('Ouvrir un autre projet', `Fermer ${project.info?.name} et ouvrir ${path} ?`, [
      { id: 'cancel', label: 'Annuler' }, { id: 'ok', label: 'Ouvrir', primary: true },
    ]);
    if (r.id !== 'ok') return false;
  }
  if (isOpen() && !(await closeProject())) return false;
  setOpening(true);
  mark('projectOpenRequested');
  try {
    const info = await ipc.projectOpen({ path });
    mark('projectInfo');
    setProjectInfo(info);
    setApp('screen', 'project');
    // Tâches parallèles : arbre, plan, recettes, état de compilation, PDF existant, espace de travail
    const [tree, outline, recipes, status, ws] = await Promise.all([
      ipc.projectListFiles().catch(() => null),
      ipc.projectGetOutline().catch(() => null),
      ipc.compileRecipes().catch(() => []),
      ipc.compileStatus().catch(() => null),
      ipc.workspaceGet().catch(() => null),
    ]);
    if (tree) loadSnapshot(tree);
    mark('fileTreeRendered');
    if (outline) setOutline(outline);
    setRecipes(recipes);
    if (status) hydrateCompile(status.last, status.running, status.lastSuccessPdf);
    restoreLayout((ws as any)?.layout);
    const restored = await restoreEditors((ws as any)?.editors);
    if (!restored && info.root.rootRel) await openFile(info.root.rootRel, { noHistory: true });
    const existing = await ipc.pdfOpenExisting({ rootRel: info.root.rootRel }).catch(() => null);
    if (existing) setPdf('doc', existing);
    if ((ws as any)?.pdf) setPdf({ zoom: (ws as any).pdf.zoom ?? 1, fit: (ws as any).pdf.fit ?? 'textWidth', page: (ws as any).pdf.page ?? 1 });
    if ((ws as any)?.terminal?.profiles?.length) {
      const { restoreTerminals } = await import('./terminal');
      restoreTerminals((ws as any).terminal.profiles);
    }
    if (S('compile.compileOnOpen') && (!existing || existing.stale)) {
      const { compile } = await import('./compile');
      void compile('build', 'open');
    }
    void ipc.projectRecentList().then(setRecent).catch(() => undefined);
    return true;
  } catch (e) {
    notify('error', (e as IpcError).message);
    return false;
  } finally {
    setOpening(false);
  }
}

export async function closeProject(): Promise<boolean> {
  if (!(await confirmCloseAll())) return false;
  flushWorkspace();
  await ipc.projectClose().catch(() => undefined);
  resetEditors();
  setProjectInfo(null);
  setOutline({ rootRel: null, nodes: [], generatedAtMs: 0 });
  loadSnapshot({ entries: [], truncated: false });
  resetCompile();
  setPdf({ doc: null, pageCount: 0, marker: null });
  setApp('screen', 'welcome');
  void ipc.projectRecentList().then(setRecent).catch(() => undefined);
  return true;
}

export async function openFolderDialog(): Promise<void> {
  const p = await dialogOpen({ directory: true });
  if (p) await openProject(p, { askIfOpen: true });
}
export async function openFileDialog(): Promise<void> {
  const p = await dialogOpen({ directory: false, filters: [{ name: 'LaTeX', extensions: ['tex', 'sty', 'cls', 'bib'] }] });
  if (!p) return;
  // Fichier dans le projet ouvert : on l'ouvre dans l'éditeur ; sinon on ouvre son dossier en mode fichier seul.
  const dir = project.info?.rootDir;
  if (dir && p.toLowerCase().startsWith(dir.toLowerCase() + '\\')) {
    await openFile(p.slice(dir.length + 1).replaceAll('\\', '/'));
  } else await openProject(p, { askIfOpen: true });
}

export async function newFile(): Promise<void> {
  if (!isOpen()) return;
  const name = await promptDialog('Nouveau fichier', 'Chemin relatif au projet :', 'sections/nouveau.tex');
  if (!name) return;
  try {
    await ipc.fsCreate({ rel: name, kind: 'file' });
    const view = await openFile(name);
    if (view && /\.tex$/.test(name)) {
      view.dispatch({ changes: { from: 0, insert: `% !TeX root = ${relToRoot(name)}\n\\section{}\n` } });
    }
  } catch (e) {
    notify('error', (e as IpcError).message);
  }
}
function relToRoot(rel: string): string {
  const root = rootRel() ?? 'main.tex';
  const depth = rel.split('/').length - 1;
  return '../'.repeat(depth) + root;
}

export async function saveAs(): Promise<void> {
  const rel = activeRel();
  if (!rel) return;
  const target = await promptDialog('Enregistrer sous', 'Nouveau chemin relatif au projet (le fichier doit rester dans le projet) :', rel);
  if (!target || target === rel) return;
  if (target.includes('..') || /^[a-zA-Z]:/.test(target)) {
    notify('warning', "Le fichier doit rester dans le dossier du projet : l'ouverture en lecture seule hors projet n'est pas prise en charge.");
    return;
  }
  const { bufferText } = await import('../state/editors');
  const text = bufferText(rel) ?? '';
  try {
    await ipc.fsWriteFile({ rel: target, text, encoding: editors.meta[rel].encoding, eol: editors.meta[rel].eol, expectedHash: null, force: false, create: true });
    await openFile(target);
  } catch (e) {
    notify('error', (e as IpcError).message);
  }
}

// ---- Espace de travail (workspace.json, debounce 1 s)
export function workspaceBlob() {
  const { pdf } = pdfRef;
  const { term } = termRef;
  return {
    version: 1,
    layout: layoutSnapshot(),
    editors: editorsSnapshot(),
    pdf: { zoom: pdf.zoom, fit: pdf.fit, page: pdf.page },
    terminal: { profiles: term.tabs.map((t) => ({ profileId: t.session.profileId, args: t.argsOverride })) },
  };
}
import { pdf } from '../state/pdf';
import { term } from '../state/terminal';
const pdfRef = { pdf };
const termRef = { term };
const saveWorkspace = debounce(() => {
  if (!isOpen()) return;
  ipc.workspaceSet(workspaceBlob()).catch(() => undefined);
}, 1000);
export const scheduleWorkspaceSave = () => saveWorkspace();
export const flushWorkspace = () => {
  saveWorkspace.flush();
  if (isOpen()) ipc.workspaceSet(workspaceBlob()).catch(() => undefined);
};

/** Dépôt de fichiers sur la fenêtre (gestionnaire Tauri) */
export async function handleDrop(paths: string[]): Promise<void> {
  const p = paths[0];
  if (!p) return;
  const dir = project.info?.rootDir;
  if (dir && p.toLowerCase().startsWith(dir.toLowerCase() + '\\')) {
    await openFile(p.slice(dir.length + 1).replaceAll('\\', '/'));
  } else await openProject(p, { askIfOpen: true });
}

export async function quit(): Promise<void> {
  const { requestQuit } = await import('./lifecycle');
  await requestQuit();
}

export function registerFileCommands(): void {
  const noProject = () => (isOpen() ? null : 'Aucun projet ouvert');
  const noFile = () => (activeRel() ? null : 'Aucun fichier actif');
  registerCommands([
    { id: 'file.new', title: 'Nouveau fichier', category: 'Fichier', run: () => void newFile(), disabled: noProject },
    { id: 'file.open', title: 'Ouvrir un fichier', category: 'Fichier', run: () => void openFileDialog() },
    { id: 'file.openFolder', title: 'Ouvrir un dossier', category: 'Fichier', run: () => void openFolderDialog() },
    { id: 'file.openRecent', title: 'Ouvrir un projet récent', category: 'Fichier', run: () => import('../state/app').then((m) => m.openPalette('files', 'projet:')) },
    { id: 'file.closeProject', title: 'Fermer le projet', category: 'Fichier', run: () => void closeProject(), disabled: noProject },
    { id: 'file.save', title: 'Enregistrer', category: 'Fichier', run: () => void saveActive(), disabled: noFile },
    { id: 'file.saveAs', title: 'Enregistrer sous', category: 'Fichier', run: () => void saveAs(), disabled: noFile },
    { id: 'file.saveAll', title: 'Tout enregistrer', category: 'Fichier', run: () => void saveAll(), disabled: noProject },
    {
      id: 'file.closeTab', title: "Fermer l'onglet", category: 'Fichier',
      run: () => {
        const g = activeGroup();
        if (!g?.active) return false;
        void closeTab(editors.activeGroup, g.active);
      },
    },
    { id: 'file.reopenClosed', title: "Rouvrir l'onglet fermé", category: 'Fichier', run: () => reopenClosed(), disabled: () => (editors.closed.length ? null : 'Aucun onglet fermé') },
    { id: 'file.setRoot', title: 'Définir le fichier actif comme racine', category: 'Fichier', run: () => import('../state/project').then((m) => m.chooseRoot(activeRel())), disabled: noFile },
    { id: 'file.autoRoot', title: 'Racine : détection automatique', category: 'Fichier', run: () => import('../state/project').then((m) => m.chooseRoot(null)), disabled: noProject },
    { id: 'app.quit', title: 'Quitter', category: 'Fichier', run: () => void quit() },
    { id: 'app.settings', title: 'Ouvrir les réglages', category: 'Affichage', run: () => openSpecialTab(SETTINGS_TAB), keywords: 'preferences options' },
    {
      id: 'file.saveFileForce', title: 'Enregistrer en écrasant la version du disque', category: 'Fichier', hidden: true,
      run: () => { const r = activeRel(); if (r) void saveFile(r, { force: true }); },
    },
  ]);
  void app;
}

export { applyChanges };
