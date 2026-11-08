// SPDX-License-Identifier: GPL-3.0-or-later
// Index des fichiers du projet (project_list_files puis fs://changed) : arbre, ouverture rapide, complétion.
import { createStore, produce } from 'solid-js/store';
import type { FsChange, FsEntry, FileTreeSnapshot } from '../ipc/types';

interface FilesState {
  entries: Record<string, FsEntry>;
  truncated: boolean;
  version: number;
  expanded: Record<string, boolean>;
  showExcluded: boolean;
}
const [files, setFiles] = createStore<FilesState>({ entries: {}, truncated: false, version: 0, expanded: {}, showExcluded: false });
export { files };

export function loadSnapshot(s: FileTreeSnapshot): void {
  const entries: Record<string, FsEntry> = {};
  for (const e of s.entries) entries[e.rel] = e;
  setFiles({ entries, truncated: s.truncated, version: files.version + 1 });
  // Dossiers de premier niveau dépliés par défaut, sauf les dossiers exclus.
  setFiles('expanded', produce((x) => {
    for (const e of s.entries) if (e.kind === 'dir' && !e.rel.includes('/') && !e.excluded && x[e.rel] === undefined) x[e.rel] = true;
  }));
}

export function applyChanges(changes: FsChange[]): void {
  setFiles(produce((s) => {
    for (const c of changes) {
      if (c.kind === 'removed') delete s.entries[c.rel];
      else {
        if (c.kind === 'renamed' && c.fromRel) delete s.entries[c.fromRel];
        const prev = s.entries[c.rel];
        s.entries[c.rel] = {
          rel: c.rel, kind: c.entryKind, sizeBytes: prev?.sizeBytes ?? 0, mtimeMs: c.mtimeMs ?? Date.now(),
          role: prev?.role ?? roleFromName(c.rel), excluded: prev?.excluded ?? false,
        };
        // Dossiers parents implicites
        const parts = c.rel.split('/');
        for (let i = 1; i < parts.length; i++) {
          const d = parts.slice(0, i).join('/');
          if (!s.entries[d]) s.entries[d] = { rel: d, kind: 'dir', sizeBytes: 0, mtimeMs: Date.now(), role: 'other', excluded: false };
        }
      }
    }
    s.version++;
  }));
}

function roleFromName(rel: string): FsEntry['role'] {
  const e = rel.split('.').pop()?.toLowerCase();
  if (e === 'tex') return 'tex';
  if (e === 'bib') return 'bib';
  if (e === 'sty') return 'sty';
  if (e === 'cls') return 'cls';
  if (e === 'pdf') return 'pdf';
  if (['png', 'jpg', 'jpeg', 'svg', 'eps'].includes(e ?? '')) return 'image';
  return 'other';
}

export function toggleExpanded(rel: string): void {
  setFiles('expanded', rel, !files.expanded[rel]);
}
export function setShowExcluded(v: boolean): void {
  setFiles('showExcluded', v);
}

/** Fichiers (pas les dossiers), visibles hors exclusions : ouverture rapide et complétion. */
export function fileList(): FsEntry[] {
  void files.version;
  return Object.values(files.entries).filter((e) => e.kind === 'file' && !e.excluded);
}

export interface TreeRow { entry: FsEntry; depth: number; name: string; hasChildren: boolean; }
/** Arbre aplati (virtualisable) : dossiers d'abord, puis fichiers, ordre alphabétique. */
export function treeRows(): TreeRow[] {
  void files.version;
  const all = Object.values(files.entries).filter((e) => files.showExcluded || !e.excluded);
  const children = new Map<string, FsEntry[]>();
  for (const e of all) {
    const parent = e.rel.includes('/') ? e.rel.slice(0, e.rel.lastIndexOf('/')) : '';
    if (!children.has(parent)) children.set(parent, []);
    children.get(parent)!.push(e);
  }
  for (const list of children.values()) {
    list.sort((a, b) => (a.kind === b.kind ? a.rel.localeCompare(b.rel, 'fr') : a.kind === 'dir' ? -1 : 1));
  }
  const rows: TreeRow[] = [];
  const visit = (parent: string, depth: number) => {
    for (const e of children.get(parent) ?? []) {
      const name = e.rel.slice(e.rel.lastIndexOf('/') + 1);
      const hasChildren = e.kind === 'dir' && (children.get(e.rel)?.length ?? 0) > 0;
      rows.push({ entry: e, depth, name, hasChildren });
      if (e.kind === 'dir' && files.expanded[e.rel]) visit(e.rel, depth + 1);
    }
  };
  visit('', 0);
  return rows;
}
