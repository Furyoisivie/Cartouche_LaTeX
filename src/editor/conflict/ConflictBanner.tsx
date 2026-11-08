// SPDX-License-Identifier: GPL-3.0-or-later
// Bandeaux d'information du fichier (UX 3.5, FS-08 à FS-10), et surface de fusion.
import { Match, Show, Switch, createSignal, onCleanup, onMount } from 'solid-js';
import type { MergeView } from '@codemirror/merge';
import {
  acceptDiskHash, dismissBanner, diskText, editors, previousText, reloadFromDisk, saveFile, setMeta, viewFor,
} from '../../state/editors';
import { notify } from '../../state/notifications';
import { basename } from '../../util/text';

export function FileBanner(props: { rel: string }) {
  const meta = () => editors.meta[props.rel];
  const b = () => meta()?.banner;
  const [merging, setMerging] = createSignal(false);
  return (
    <Show when={b()}>
      {(banner) => (
        <>
          <div class="banner" role="status" classList={{ warn: banner().kind !== 'reloaded' }}>
            <span class="bar" />
            <Switch>
              <Match when={banner().kind === 'reloaded'}>
                <span class="grow">
                  Modifié sur le disque par <b>{(banner() as { by: string }).by}</b>
                  {(banner() as { by: string }).by === 'claude' || (banner() as { by: string }).by === 'codex' ? ' (terminal)' : ''} et rechargé.
                </span>
                <button class="lnk" onClick={() => setMerging(true)}>Voir les changements</button>
                <button class="lnk" onClick={() => dismissBanner(props.rel)}>OK</button>
              </Match>
              <Match when={banner().kind === 'conflict'}>
                <span class="grow">Modifié sur le disque. Vos modifications ne sont pas enregistrées.</span>
                <button class="lnk" onClick={() => setMerging(true)}>Comparer et fusionner</button>
                <button class="lnk" onClick={() => void saveFile(props.rel, { force: true })}>Garder ma version</button>
                <button class="lnk" onClick={() => void reloadFromDisk(props.rel)}>Recharger</button>
              </Match>
              <Match when={banner().kind === 'deleted'}>
                <span class="grow">Ce fichier a été supprimé du disque.</span>
                <button class="lnk" onClick={() => void saveFile(props.rel, { create: true })}>Enregistrer pour le recréer</button>
                <button class="lnk" onClick={() => import('../../state/editors').then((m) => m.closeTab(m.editors.activeGroup, props.rel, { force: true }))}>Fermer</button>
              </Match>
              <Match when={banner().kind === 'encoding'}>
                <span class="grow">{(banner() as { message: string }).message}</span>
                <button class="lnk" onClick={() => void saveFile(props.rel, { encoding: 'utf-8' })}>Convertir en UTF-8</button>
                <button class="lnk" onClick={() => dismissBanner(props.rel)}>Fermer</button>
              </Match>
              <Match when={banner().kind === 'readOnly'}>
                <span class="grow">Fichier en lecture seule : les modifications ne peuvent pas être enregistrées.</span>
                <button class="lnk" onClick={() => dismissBanner(props.rel)}>OK</button>
              </Match>
            </Switch>
          </div>
          <Show when={merging()}>
            <MergeSurface rel={props.rel} mode={banner().kind === 'conflict' ? 'merge' : 'review'} onClose={() => setMerging(false)} />
          </Show>
        </>
      )}
    </Show>
  );
}

function MergeSurface(props: { rel: string; mode: 'merge' | 'review'; onClose: () => void }) {
  let host!: HTMLDivElement;
  let mv: MergeView | null = null;
  let diskHash = '';
  const [ready, setReady] = createSignal(false);
  onMount(async () => {
    const d = await diskText(props.rel);
    const view = viewFor(props.rel);
    if (!d || !view) return props.onClose();
    diskHash = d.hash;
    const { createMergeView } = await import('./merge');
    // Fusion : disque contre tampon. Revue (rechargement externe) : version précédente contre version disque.
    if (props.mode === 'merge') mv = createMergeView(host, d.text, view.state.doc.toString());
    else mv = createMergeView(host, previousText(props.rel) ?? d.text, d.text, true);
    setReady(true);
    setMeta(props.rel, 'merging', true);
  });
  onCleanup(() => {
    mv?.destroy();
    setMeta(props.rel, 'merging', false);
  });
  const apply = async () => {
    const view = viewFor(props.rel);
    if (!view || !mv) return;
    const text = mv.b.state.doc.toString();
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } });
    acceptDiskHash(props.rel, diskHash);
    setMeta(props.rel, 'disk', 'ok');
    setMeta(props.rel, 'autoSaveSuspended', false);
    setMeta(props.rel, 'banner', null);
    props.onClose();
    if (await saveFile(props.rel)) notify('success', `${basename(props.rel)} fusionné et enregistré.`);
  };
  return (
    <div class="merge-surface">
      <div class="merge-head">
        <Show when={props.mode === 'merge'} fallback={<><span><b>Avant</b></span><span class="grow" /><span><b>Après la modification externe</b></span></>}>
          <span><b>Disque</b> (lecture seule)</span>
          <span class="grow" />
          <span><b>Votre version</b> (modifiable)</span>
        </Show>
      </div>
      <div class="merge-host" ref={host} />
      <div class="merge-foot">
        <Show when={props.mode === 'merge'} fallback={<button class="btn" onClick={props.onClose}>Fermer</button>}>
          <span class="hint">Les flèches de la gouttière reprennent un bloc du disque dans votre version.</span>
          <span class="grow" />
          <button class="btn" onClick={props.onClose}>Annuler</button>
          <button class="btn primary" disabled={!ready()} onClick={() => void apply()}>Valider la fusion et enregistrer</button>
        </Show>
      </div>
    </div>
  );
}
