// SPDX-License-Identifier: GPL-3.0-or-later
// Onglets de sessions + groupe "Nouveau :" avec les 5 profils (TRM-04, TRM-08). Point --accent si sortie
// non lue ; profils indisponibles en --fg-3 avec l'infobulle "claude introuvable dans le PATH".
import { For, Show } from 'solid-js';
import { Icon } from '../components/Icon';
import { openMenu } from '../components/Menu';
import { activateSession, term } from '../state/terminal';
import { closeSession, newTerminal } from '../commands/terminal';

const LAUNCH_ORDER = ['powershell', 'cmd', 'ollama', 'claude', 'codex'];

export function TerminalTabs(props: { compact?: boolean }) {
  const profiles = () => [...term.profiles].sort((a, b) => (LAUNCH_ORDER.indexOf(a.id) + 99) % 99 - (LAUNCH_ORDER.indexOf(b.id) + 99) % 99);
  return (
    <div class="ttools">
      <div class="sessions">
        <For each={term.tabs}>
          {(t) => (
            <div class="sess" classList={{ on: t.session.sessionId === term.active, exited: t.exited }} role="tab" aria-selected={t.session.sessionId === term.active}
              onClick={() => activateSession(t.session.sessionId)} title={`${t.session.exe} (PID ${t.session.pid})`}>
              <Icon name="term" size={13} />
              {t.session.title}
              <Show when={t.unread}><span class="pip" title="Nouvelle sortie" /></Show>
              <button class="x mini" aria-label={`Fermer ${t.session.title}`} onClick={(e) => { e.stopPropagation(); void closeSession(t.session.sessionId); }}>
                <svg viewBox="0 0 10 10"><path d="M1 1l8 8M9 1L1 9" /></svg>
              </button>
            </div>
          )}
        </For>
      </div>
      <span class="grow" />
      <div class="launch">
        <span class="lb">Nouveau :</span>
        <Show when={!props.compact} fallback={
          <button onClick={(e) => openMenu(profiles().map((p) => ({ label: p.label, disabled: p.available ? false : (p.unavailableReason ?? 'Introuvable'), run: () => void newTerminal(p.id) })), e.currentTarget)}>Profil<Icon name="chev" size={12} /></button>
        }>
          <For each={profiles()}>
            {(p) => (
              <button
                classList={{ na: !p.available }}
                title={p.available ? `${p.label} (${p.resolvedExe ?? p.command})${p.submenu.length ? ', clic droit : autres commandes' : ''}` : (p.unavailableReason ?? `${p.command} introuvable dans le PATH, voir Réglages > Agents`)}
                onClick={() => void newTerminal(p.id)}
                onContextMenu={(e) => {
                  if (!p.submenu.length) return;
                  e.preventDefault();
                  openMenu([{ label: p.label, run: () => void newTerminal(p.id) }, ...p.submenu.map((s) => ({ label: s.label, run: () => void newTerminal(p.id, s.args) }))], { x: e.clientX, y: e.clientY });
                }}
              >
                {p.label}
              </button>
            )}
          </For>
        </Show>
      </div>
    </div>
  );
}
