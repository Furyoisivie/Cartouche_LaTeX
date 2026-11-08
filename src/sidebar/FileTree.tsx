// SPDX-License-Identifier: GPL-3.0-or-later
// Explorateur du projet (UX 3.4) : arbre virtualisé, repère racine, fichiers inclus en --fg, autres en --fg-2,
// fichiers auxiliaires masqués (filtre réglable), menu contextuel (nouveau, renommer, supprimer, racine).
import { Show, createMemo, createSignal } from 'solid-js';
import { VirtualList } from '../components/VirtualList';
import { Icon } from '../components/Icon';
import { openMenu } from '../components/Menu';
import { confirmDialog, promptDialog } from '../components/Dialog';
import * as ipc from '../ipc/commands';
import type { FsEntry, IpcError } from '../ipc/types';
import { files, setShowExcluded, toggleExpanded, treeRows } from '../state/files';
import { chooseRoot, project, rootRel } from '../state/project';
import { activeRel, openFile } from '../state/editors';
import { notify } from '../state/notifications';
import { isTexLike } from '../util/paths';

function fileIcon(e: FsEntry, open: boolean) {
  if (e.kind === 'dir') return <Icon name={open ? 'folderOpen' : 'folder'} size={14} />;
  if (e.role === 'image') return <Icon name="image" size={14} />;
  return <Icon name="file" size={14} />;
}

export function FileTreeView() {
  const rows = createMemo(() => treeRows());
  const included = createMemo(() => new Set(project.info?.root.includes ?? []));
  const [sel, setSel] = createSignal(-1);
  const open = (e: FsEntry, preview: boolean) => {
    if (e.kind === 'dir') return toggleExpanded(e.rel);
    if (isTexLike(e.rel) || ['other', 'tex', 'bib', 'sty', 'cls'].includes(e.role)) void openFile(e.rel, { preview });
    else notify('info', `${e.rel} : aperçu non pris en charge dans l'éditeur.`);
  };
  const ctx = (ev: MouseEvent, e: FsEntry) => {
    ev.preventDefault();
    const dir = e.kind === 'dir' ? e.rel : e.rel.includes('/') ? e.rel.slice(0, e.rel.lastIndexOf('/')) : '';
    openMenu([
      { label: 'Nouveau fichier...', run: () => void create(dir, 'file') },
      { label: 'Nouveau dossier...', run: () => void create(dir, 'dir') },
      { separator: true },
      { label: 'Ouvrir', disabled: e.kind === 'dir', run: () => open(e, false) },
      { label: 'Définir comme racine', disabled: !e.rel.endsWith('.tex'), run: () => void chooseRoot(e.rel) },
      { label: 'Renommer...', run: () => void rename(e) },
      { label: 'Supprimer (Corbeille)', danger: true, run: () => void remove(e) },
      { separator: true },
      { label: 'Copier le chemin relatif', run: () => void navigator.clipboard?.writeText(e.rel) },
    ], { x: ev.clientX, y: ev.clientY });
  };
  const onKey = (ev: KeyboardEvent) => {
    const list = rows();
    if (ev.key === 'ArrowDown') { ev.preventDefault(); setSel((i) => Math.min(list.length - 1, i + 1)); }
    else if (ev.key === 'ArrowUp') { ev.preventDefault(); setSel((i) => Math.max(0, i - 1)); }
    else if (ev.key === 'Enter') { const r = list[sel()]; if (r) open(r.entry, false); }
    else if (ev.key === 'ArrowRight' || ev.key === 'ArrowLeft') {
      const r = list[sel()];
      if (r?.entry.kind === 'dir' && !!files.expanded[r.entry.rel] !== (ev.key === 'ArrowRight')) toggleExpanded(r.entry.rel);
    }
  };
  return (
    <>
      <div class="phead">Fichiers<span class="grow" />
        <button class="ibtn" title="Nouveau fichier" onClick={() => void create('', 'file')}><Icon name="filePlus" size={14} /></button>
        <button class="ibtn" classList={{ on: files.showExcluded }} title={files.showExcluded ? 'Masquer les fichiers auxiliaires' : 'Afficher les fichiers auxiliaires'} onClick={() => setShowExcluded(!files.showExcluded)}>
          <Icon name="more" size={14} />
        </button>
      </div>
      <Show when={rows().length} fallback={<div class="tree-skeleton" aria-hidden="true"><i /><i /><i style={{ width: '60%' }} /></div>}>
        <VirtualList items={rows()} rowHeight={22} class="tree" role="tree" ariaLabel="Fichiers du projet" tabIndex={0} onKeyDown={onKey} scrollToIndex={sel()} scope="list">
          {(r, i) => (
            <div
              class="row"
              classList={{
                cur: r.entry.rel === activeRel(),
                sel: i() === sel(),
                dim: r.entry.kind === 'file' && r.entry.role === 'tex' && r.entry.rel !== rootRel() && !included().has(r.entry.rel),
                other: r.entry.kind === 'file' && !['tex', 'bib', 'sty', 'cls'].includes(r.entry.role),
                excl: r.entry.excluded,
              }}
              role="treeitem"
              aria-level={r.depth + 1}
              aria-expanded={r.entry.kind === 'dir' ? !!files.expanded[r.entry.rel] : undefined}
              style={{ 'padding-left': `${6 + r.depth * 12}px` }}
              title={r.entry.rel}
              onClick={() => { setSel(i()); open(r.entry, true); }}
              onDblClick={() => open(r.entry, false)}
              onContextMenu={(e) => ctx(e, r.entry)}
            >
              <span class="tw">
                <Show when={r.entry.kind === 'dir'}>
                  <svg viewBox="0 0 10 10">{files.expanded[r.entry.rel] ? <path d="M2 3l3 4 3-4" /> : <path d="M3 2l4 3-4 3" />}</svg>
                </Show>
              </span>
              <span class="kind">{fileIcon(r.entry, !!files.expanded[r.entry.rel])}</span>
              <span class="t">{r.name}</span>
              <Show when={r.entry.rel === rootRel()}><span class="root-mark" title="Document racine" /></Show>
            </div>
          )}
        </VirtualList>
      </Show>
    </>
  );
}

async function create(dir: string, kind: 'file' | 'dir') {
  const name = await promptDialog(kind === 'file' ? 'Nouveau fichier' : 'Nouveau dossier', 'Nom (chemin relatif au dossier) :', kind === 'file' ? 'nouveau.tex' : 'dossier');
  if (!name) return;
  const rel = dir ? `${dir}/${name}` : name;
  try {
    await ipc.fsCreate({ rel, kind });
    if (kind === 'file') void openFile(rel);
  } catch (e) {
    notify('error', (e as IpcError).message);
  }
}
async function rename(e: FsEntry) {
  const to = await promptDialog('Renommer', 'Nouveau chemin relatif au projet :', e.rel);
  if (!to || to === e.rel) return;
  try {
    await ipc.fsRename({ fromRel: e.rel, toRel: to });
  } catch (err) {
    notify('error', (err as IpcError).message);
  }
}
async function remove(e: FsEntry) {
  if (!(await confirmDialog('Supprimer', `Envoyer ${e.rel} à la Corbeille ?`, 'Supprimer'))) return;
  try {
    await ipc.fsDelete({ rel: e.rel });
  } catch (err) {
    notify('error', (err as IpcError).message);
  }
}
