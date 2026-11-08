// SPDX-License-Identifier: GPL-3.0-or-later
// Barre d'activité (UX 3.3) : vues MVP, emplacements v1 réservés (registre), Réglages en bas.
import { For, Show } from 'solid-js';
import { Icon } from '../components/Icon';
import { layout, setSideView, type SideView } from '../state/layout';
import { runCommand } from '../palette/commandRegistry';
import { shortcutFor } from '../keyboard/dispatcher';
import { editors, SETTINGS_TAB, activeTab } from '../state/editors';

interface ActivityItem { id: SideView | string; icon: string; title: string; command: string | null; lot: 'mvp' | 'v1' | 'v2'; }

/** Registre de la barre d'activité : les vues v1 (Alt+4 à Alt+7) sont réservées et masquées au MVP. */
export const ACTIVITY: ActivityItem[] = [
  { id: 'files', icon: 'files', title: 'Fichiers', command: 'view.sideFiles', lot: 'mvp' },
  { id: 'outline', icon: 'outline', title: 'Structure', command: 'view.sideOutline', lot: 'mvp' },
  { id: 'search', icon: 'search', title: 'Rechercher', command: 'view.sideSearch', lot: 'mvp' },
  { id: 'labels', icon: 'tag', title: 'Labels et citations (v1)', command: null, lot: 'v1' },
  { id: 'snippets', icon: 'braces', title: 'Snippets (v1)', command: null, lot: 'v1' },
  { id: 'kb', icon: 'book', title: 'Base de connaissances (v1)', command: null, lot: 'v1' },
  { id: 'agents', icon: 'plug', title: 'Serveur MCP et agents (v1)', command: null, lot: 'v1' },
];

export function ActivityBar() {
  const visible = () => ACTIVITY.filter((a) => a.lot === 'mvp');
  return (
    <nav class="activity" aria-label="Vues" data-zone="activity">
      <For each={visible()}>
        {(a) => (
          <button
            classList={{ on: layout.sideOpen && layout.sideView === a.id }}
            aria-pressed={layout.sideOpen && layout.sideView === a.id}
            title={`${a.title}${a.command && shortcutFor(a.command) ? ` (${shortcutFor(a.command)})` : ''}`}
            onClick={() => setSideView(a.id as SideView)}
          >
            <Icon name={a.icon} size={18} />
          </button>
        )}
      </For>
      <div class="spacer" />
      <Show when={true}>
        <button
          classList={{ on: activeTab() === SETTINGS_TAB }}
          title={`Réglages (${shortcutFor('app.settings') ?? 'Ctrl+,'})`}
          onClick={() => runCommand('app.settings')}
        >
          <Icon name="sliders" size={18} />
        </button>
      </Show>
      <span class="sr-only">{editors.groups.length}</span>
    </nav>
  );
}
