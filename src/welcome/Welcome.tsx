// SPDX-License-Identifier: GPL-3.0-or-later
// Écran d'accueil (UX 6.1) : titre, trois actions textuelles, projets récents, état de l'environnement sur une
// ligne de cellules. Aucun visuel décoratif.
import { For, Show, onMount } from 'solid-js';
import * as ipc from '../ipc/commands';
import { project, setRecent } from '../state/project';
import { app, setApp } from '../state/app';
import { ai, refreshStatus } from '../state/assistant';
import { runCommand } from '../palette/commandRegistry';
import { shortcutFor } from '../keyboard/dispatcher';
import { openProject } from '../commands/file';
import { fmtRelative } from '../util/text';
import { openMenu } from '../components/Menu';

export function Welcome() {
  onMount(async () => {
    setRecent(await ipc.projectRecentList().catch(() => []));
    if (!app.env) void ipc.envDetect({ force: false }).then((r) => setApp({ env: r, hardware: r.hardware })).catch(() => undefined);
    void refreshStatus(true);
  });
  const env = (id: string) => app.env?.items.find((i) => i.id === id);
  const cell = (label: string, id: string) => {
    const it = env(id);
    const g = !it ? 'g-idle' : it.state === 'found' ? 'g-ok' : it.state === 'warning' ? 'g-warn' : it.state === 'checking' ? 'g-idle' : 'g-idle';
    return <span class="cell"><span class={`g ${g}`} />{label} {it ? (it.version ?? (it.state === 'missing' ? 'absent' : '')) : '...'}</span>;
  };
  return (
    <div class="welcome" data-zone="editor">
      <div class="welcome-col">
        <h1>Cartouche</h1>
        <p class="welcome-sub">Ouvrez un dossier pour commencer.</p>
        <div class="welcome-actions">
          <button class="lnk-row" onClick={() => runCommand('file.openFolder')}><span>Ouvrir un dossier...</span><kbd>{shortcutFor('file.openFolder')}</kbd></button>
          <button class="lnk-row" onClick={() => runCommand('file.open')}><span>Ouvrir un fichier .tex...</span><kbd>{shortcutFor('file.open')}</kbd></button>
          <button class="lnk-row" onClick={() => runCommand('file.openFolder')}><span>Nouveau document à partir d'un modèle...</span><kbd>{shortcutFor('file.new')}</kbd></button>
          <button class="lnk-row dis" disabled title="Disponible en v2"><span>Cloner un dépôt... (v2)</span></button>
        </div>
        <h2>Récents</h2>
        <Show when={project.recent.length} fallback={<p class="welcome-sub">Aucun projet récent.</p>}>
          <div class="recent-list">
            <For each={project.recent}>
              {(r) => (
                <button class="recent" classList={{ missing: !r.exists }} title={r.exists ? r.path : `Introuvable : ${r.path}`}
                  onClick={() => r.exists && void openProject(r.path)}
                  onContextMenu={(e) => { e.preventDefault(); openMenu([{ label: 'Retirer de la liste', run: async () => setRecent(await ipc.projectRecentRemove({ path: r.path })) }], { x: e.clientX, y: e.clientY }); }}>
                  <span class="rn">{r.name}{r.exists ? '' : ' (introuvable)'}</span>
                  <span class="rp">{r.path}</span>
                  <span class="rd">{fmtRelative(r.openedAtMs)}</span>
                </button>
              )}
            </For>
          </div>
        </Show>
        <div class="welcome-env">
          {cell('TeX', 'texDistribution')}
          <span class="cell"><span class={`g ${ai.status?.state === 'online' ? 'g-ok' : ai.status?.state === 'offline' ? 'g-warn' : 'g-idle'}`} />Ollama {ai.status?.state === 'online' ? ai.status.version : ai.status?.state === 'offline' ? 'arrêté' : ai.status?.state === 'notInstalled' ? 'absent' : '...'}</span>
          {cell('Claude Code', 'claude')}
          <button class="cell lnk" onClick={() => runCommand('help.checkEnv')}>Vérifier l'environnement</button>
        </div>
      </div>
    </div>
  );
}
