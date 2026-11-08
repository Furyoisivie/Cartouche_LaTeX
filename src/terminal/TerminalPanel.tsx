// SPDX-License-Identifier: GPL-3.0-or-later
// Panneau terminal : onglets et zone xterm. Le module xterm est chargé au premier terminal (UI-11) ; le
// conteneur affiche un état vide sinon. La fin d'un processus affiche "[processus terminé, code 0]" et "Relancer".
import { For, Show, createEffect, on, onCleanup, onMount } from 'solid-js';
import { TerminalTabs } from './TerminalTabs';
import { activeTab, loadProfiles, markExited, term } from '../state/terminal';
import { newTerminal, restartSession, xtermHost, runPendingRestore, pendingRestoreItems, dismissPendingRestore } from '../commands/terminal';
import { onPtyExit } from '../ipc/events';
import { S } from '../state/settings';
import { effectiveTheme } from '../commands/view';

let exitListener = false;

export function TerminalPanel(props: { compact?: boolean }) {
  let host!: HTMLDivElement;
  onMount(async () => {
    if (!term.profiles.length) void loadProfiles();
    if (!exitListener) {
      exitListener = true;
      await onPtyExit((e) => {
        markExited(e.sessionId, e.exitCode);
        void xtermHost().then((h) => h.writeNote(e.sessionId, `[processus terminé, code ${e.exitCode ?? 'inconnu'}]`));
      });
    }
  });
  // Monte la session active dans le conteneur
  createEffect(on(() => term.active, async (id) => {
    if (!id) return;
    const h = await xtermHost();
    h.mountSession(id, host);
  }));
  // Thème et police recalculés depuis les jetons (UI-06)
  createEffect(on(() => [effectiveTheme(), S('terminal.fontSize'), S('terminal.fontFamily'), S('editor.fontFamily'), S('terminal.scrollback')], () => {
    if (term.tabs.length) void xtermHost().then((h) => requestAnimationFrame(() => h.refreshAll()));
  }, { defer: true }));
  onCleanup(() => undefined);
  const a = () => activeTab();
  return (
    <div class="term-panel" data-scope="terminal">
      <TerminalTabs compact={props.compact} />
      <div class="term-wrap">
        <div class="term-host" ref={host} style={{ display: term.tabs.length ? undefined : 'none' }} />
        <Show when={a()?.exited}>
          <div class="term-exit">
            <span>[processus terminé, code {a()!.exitCode ?? 'inconnu'}]</span>
            <button class="btn" onClick={() => void restartSession(a()!.session.sessionId)}>Relancer</button>
          </div>
        </Show>
        <Show when={!term.tabs.length}>
          <div class="term-empty">
            <Show when={pendingRestoreItems().length}>
              <p>Session précédente : {pendingRestoreItems().map((r) => r.label).join(', ')}.</p>
              <div class="empty-a">
                <button class="btn primary" onClick={() => void runPendingRestore()}>Rouvrir les terminaux</button>
                <button class="lnk" onClick={dismissPendingRestore}>Ignorer</button>
              </div>
            </Show>
            <p>Aucun terminal ouvert.</p>
            <div class="empty-a">
              <For each={term.profiles.filter((p) => p.available).slice(0, 4)}>
                {(p) => <button class="btn" onClick={() => void newTerminal(p.id)}>{p.label}</button>}
              </For>
            </div>
          </div>
        </Show>
      </div>
    </div>
  );
}

export function zoomTerminal(dir: 1 | -1 | 0): void {
  void xtermHost().then((h) => h.zoom(dir));
}
