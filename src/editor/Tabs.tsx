// SPDX-License-Identifier: GPL-3.0-or-later
// Barre d'onglets (ED-05) : point plein si sale, repère racine, italique pour l'aperçu, défilement horizontal,
// réordonnancement par événements de pointeur (jamais `draggable`, 3.3), menu contextuel.
import { For, Show } from 'solid-js';
import { Icon } from '../components/Icon';
import { openMenu } from '../components/Menu';
import { closeTabs, closeTab, editors, isSpecialTab, moveTab, pinTab, setActive, split, SETTINGS_TAB } from '../state/editors';
import { chooseRoot, project, rootRel } from '../state/project';
import { titleWithKey } from '../keyboard/dispatcher';
import { basename } from '../util/text';
import { isMock } from '../ipc/transport';
import { notify } from '../state/notifications';

function tabLabel(t: string) {
  return t === SETTINGS_TAB ? 'Réglages' : basename(t);
}

export function Tabs(props: { group: number }) {
  let strip!: HTMLDivElement;
  const g = () => editors.groups[props.group];

  const onPointerDown = (e: PointerEvent, tab: string, index: number) => {
    if (e.button === 1) {
      e.preventDefault();
      void closeTab(props.group, tab);
      return;
    }
    if (e.button !== 0) return;
    const el = e.currentTarget as HTMLElement;
    const startX = e.clientX;
    let dragging = false;
    let current = index;
    el.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent) => {
      if (!dragging && Math.abs(ev.clientX - startX) < 6) return;
      dragging = true;
      el.classList.add('dragging');
      const tabs = [...strip.querySelectorAll<HTMLElement>('.tab')];
      const target = tabs.findIndex((t) => {
        const r = t.getBoundingClientRect();
        return ev.clientX >= r.left && ev.clientX < r.right;
      });
      if (target >= 0 && target !== current) {
        moveTab(props.group, current, target);
        current = target;
      }
    };
    const up = () => {
      el.classList.remove('dragging');
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
      el.removeEventListener('pointercancel', up);
      if (!dragging) setActive(props.group, tab);
    };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
    el.addEventListener('pointercancel', up);
  };

  const context = (e: MouseEvent, tab: string) => {
    e.preventDefault();
    const tabs = g().tabs;
    const i = tabs.indexOf(tab);
    const special = isSpecialTab(tab);
    openMenu([
      { label: 'Fermer', hint: 'Ctrl+W', run: () => void closeTab(props.group, tab) },
      { label: 'Fermer les autres', run: () => void closeTabs(props.group, tabs.filter((t) => t !== tab)), disabled: tabs.length < 2 },
      { label: 'Fermer à droite', run: () => void closeTabs(props.group, tabs.slice(i + 1)), disabled: i === tabs.length - 1 },
      { separator: true },
      { label: 'Définir comme racine', run: () => void chooseRoot(tab), disabled: special || !tab.endsWith('.tex') ? 'Seul un fichier .tex peut être racine' : false },
      { label: "Afficher dans l'Explorateur", disabled: special, run: () => void reveal(tab) },
      { label: 'Copier le chemin', disabled: special, run: () => void navigator.clipboard?.writeText(fullPath(tab)) },
      { label: 'Copier le chemin relatif', disabled: special, run: () => void navigator.clipboard?.writeText(tab) },
      { separator: true },
      { label: 'Ouvrir dans le groupe de droite', disabled: special, run: () => { split('vertical'); } },
    ], { x: e.clientX, y: e.clientY });
  };

  return (
    <div class="tabs" role="tablist" aria-label={`Onglets du groupe ${props.group + 1}`}>
      <div class="tab-strip" ref={strip} onWheel={(e) => { if (e.deltaY) { strip.scrollLeft += e.deltaY; e.preventDefault(); } }}>
        <For each={g()?.tabs ?? []}>
          {(t, i) => {
            const meta = () => editors.meta[t];
            const on = () => g().active === t;
            return (
              <div
                class="tab"
                classList={{ on: on(), preview: g().preview === t, deleted: meta()?.disk === 'deleted', ro: !!meta()?.readOnly }}
                role="tab"
                aria-selected={on()}
                tabIndex={on() ? 0 : -1}
                title={isSpecialTab(t) ? tabLabel(t) : t}
                onPointerDown={(e) => onPointerDown(e, t, i())}
                onDblClick={() => pinTab(props.group, t)}
                onContextMenu={(e) => context(e, t)}
                onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') setActive(props.group, t); }}
              >
                <Show when={t === rootRel()}><span class="root" title="Document racine" /></Show>
                <Show when={t === SETTINGS_TAB}><Icon name="sliders" size={13} /></Show>
                <span class="tab-name">{tabLabel(t)}</span>
                <Show when={meta()?.readOnly}><span class="tab-ro">lecture seule</span></Show>
                <button
                  class="x"
                  classList={{ dirty: !!meta()?.dirty }}
                  aria-label={meta()?.dirty ? `${tabLabel(t)} : non enregistré, fermer` : `Fermer ${tabLabel(t)}`}
                  title={meta()?.dirty ? 'Non enregistré' : titleWithKey('Fermer', 'file.closeTab')}
                  onPointerDown={(e) => e.stopPropagation()}
                  onClick={(e) => { e.stopPropagation(); void closeTab(props.group, t); }}
                >
                  <Show when={meta()?.dirty} fallback={<svg viewBox="0 0 10 10"><path d="M1 1l8 8M9 1L1 9" /></svg>}>
                    <span class="dot" />
                  </Show>
                </button>
              </div>
            );
          }}
        </For>
      </div>
      <span class="grow" />
      <button class="ibtn" title={editors.groups.length > 1 ? 'Disposer en haut et bas' : "Scinder l'éditeur"} onClick={() => split(editors.groups.length > 1 && editors.splitDir === 'vertical' ? 'horizontal' : 'vertical')}>
        <Icon name={editors.groups.length > 1 && editors.splitDir === 'vertical' ? 'splitH' : 'split'} />
      </button>
      <button
        class="ibtn"
        title="Plus"
        onClick={(e) => openMenu([
          { label: 'Fermer tous les onglets', run: () => void closeTabs(props.group, [...g().tabs]) },
          { label: 'Rouvrir l\'onglet fermé', disabled: !editors.closed.length, run: () => import('../state/editors').then((m) => m.reopenClosed()) },
          { separator: true },
          { label: 'Scinder côte à côte', run: () => split('vertical') },
          { label: 'Scinder en haut et bas', run: () => split('horizontal') },
          { label: 'Fermer la scission', disabled: editors.groups.length < 2, run: () => import('../state/editors').then((m) => m.unsplit()) },
        ], e.currentTarget)}
      >
        <Icon name="more" />
      </button>
    </div>
  );
}

function fullPath(rel: string) {
  return (project.info?.rootDir ?? '') + '\\' + rel.replaceAll('/', '\\');
}
async function reveal(rel: string) {
  if (isMock()) return void notify('info', `Backend simulé : ${fullPath(rel)}`);
  const o = await import('@tauri-apps/plugin-opener');
  await o.revealItemInDir(fullPath(rel));
}
