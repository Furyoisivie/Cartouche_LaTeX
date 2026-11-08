// SPDX-License-Identifier: GPL-3.0-or-later
import { Match, Switch } from 'solid-js';
import { layout } from '../state/layout';
import { OutlineView } from '../sidebar/Outline';
import { FileTreeView } from '../sidebar/FileTree';
import { SearchView } from '../sidebar/SearchView';
import { OpenFiles } from '../sidebar/OpenFiles';

export function Sidebar() {
  return (
    <aside class="side" aria-label="Barre latérale" data-zone="side">
      <Switch>
        <Match when={layout.sideView === 'outline'}><OutlineView /></Match>
        <Match when={layout.sideView === 'files'}><FileTreeView /></Match>
        <Match when={layout.sideView === 'search'}><SearchView /></Match>
      </Switch>
      <OpenFiles />
    </aside>
  );
}
