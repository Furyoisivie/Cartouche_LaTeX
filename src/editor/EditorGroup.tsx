// SPDX-License-Identifier: GPL-3.0-or-later
// Groupe d'éditeur : onglets, fil d'Ariane, bandeaux, vue CodeMirror (une par groupe), barre de diff,
// états vides (aucun onglet, projet sans .tex), onglet Réglages.
import { For, Match, Show, Switch, createEffect, lazy, on, onCleanup, onMount } from 'solid-js';
import { EditorView } from '@codemirror/view';
import { EditorState } from '@codemirror/state';
import { Tabs } from './Tabs';
import { Breadcrumb } from './Breadcrumb';
import { FileBanner } from './conflict/ConflictBanner';
import {
  dispatchFor, editors, focusGroup, registerGroupView, syncGroupViews, SETTINGS_TAB, isSpecialTab, viewOfGroup as viewOf,
} from '../state/editors';
import { project } from '../state/project';
import { layout, winH } from '../state/layout';
import { shortcutFor } from '../keyboard/dispatcher';
import { runCommand } from '../palette/commandRegistry';
import { acceptAll, rejectAll } from './diff/DiffController';
import { setAcceptAndRecompile } from '../commands/ai';
import { cartoucheTheme } from './cm/theme';

const SettingsTab = lazy(() => import('../settings/SettingsTab'));

function DiffBar(props: { rel: string; group: number }) {
  const d = () => editors.meta[props.rel]?.diff;
  return (
    <Show when={d()}>
      <div class="hunkbar top" role="toolbar" aria-label="Diff proposé">
        <span>{d()!.label}</span>
        <span class="grow" />
        <button class="btn primary" onClick={() => acceptAll(viewOf(props.group))}>Tout accepter<kbd>Ctrl+Shift+Y</kbd></button>
        <button class="btn" onClick={() => rejectAll(viewOf(props.group))}>Tout rejeter<kbd>Échap</kbd></button>
        <button class="btn ghost" onClick={() => { setAcceptAndRecompile(); acceptAll(viewOf(props.group)); void runCommand('compile.build'); }}>Accepter et recompiler</button>
      </div>
    </Show>
  );
}

function NoTabs() {
  const rows: [string, string][] = [
    ['Ouvrir un fichier', 'palette.quickOpen'],
    ['Compiler', 'compile.build'],
    ['Commandes', 'palette.commands'],
    ['Structure du document', 'view.sideOutline'],
    ['Terminal', 'terminal.toggle'],
    ['Assistant', 'ai.open'],
  ];
  return (
    <div class="empty">
      <div class="empty-col">
        <p class="empty-t">Aucun fichier ouvert.</p>
        <table class="keys-table">
          <tbody>
            <For each={rows}>
              {([label, cmd]) => (
                <tr>
                  <td><button class="lnk" onClick={() => runCommand(cmd)}>{label}</button></td>
                  <td><kbd>{shortcutFor(cmd)}</kbd></td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </div>
    </div>
  );
}

function NoTex() {
  return (
    <div class="empty">
      <div class="empty-col">
        <p class="empty-t">Ce dossier ne contient pas de fichier .tex.</p>
        <div class="empty-a">
          <button class="btn primary" onClick={() => runCommand('file.new')}>Nouveau document à partir d'un modèle</button>
          <button class="btn" onClick={() => runCommand('file.openFolder')}>Ouvrir un autre dossier</button>
        </div>
      </div>
    </div>
  );
}

export function EditorGroup(props: { index: number }) {
  let host!: HTMLDivElement;
  const g = () => editors.groups[props.index];
  const active = () => g()?.active ?? null;
  const isFile = () => !!active() && !isSpecialTab(active()!);
  onMount(() => {
    const view = new EditorView({
      state: EditorState.create({ doc: '', extensions: [cartoucheTheme] }),
      parent: host,
      dispatchTransactions: (trs, v) => trs.forEach((tr) => dispatchFor(v, tr)),
    });
    registerGroupView(props.index, view);
    syncGroupViews();
    view.contentDOM.addEventListener('focus', () => focusGroup(props.index));
    onCleanup(() => {
      registerGroupView(props.index, null);
      view.destroy();
    });
  });
  createEffect(on(active, () => syncGroupViews(), { defer: true }));
  const showCrumbs = () => winH() > 820 && !layout.focus;
  return (
    <section
      class="editor"
      classList={{ focused: editors.activeGroup === props.index && editors.groups.length > 1 }}
      aria-label={`Éditeur ${props.index + 1}`}
      onMouseDown={() => focusGroup(props.index)}
    >
      <Tabs group={props.index} />
      <Show when={isFile() && showCrumbs()}><Breadcrumb rel={active()!} /></Show>
      <Show when={isFile()}><FileBanner rel={active()!} /></Show>
      <Show when={isFile()}><DiffBar rel={active()!} group={props.index} /></Show>
      <div class="code-host" ref={host} data-scope="editor" style={{ display: isFile() ? undefined : 'none' }} />
      <Switch>
        <Match when={active() === SETTINGS_TAB}><SettingsTab /></Match>
        <Match when={!active() && project.info && !project.info.hasTexFiles}><NoTex /></Match>
        <Match when={!active()}><NoTabs /></Match>
      </Switch>
    </section>
  );
}
