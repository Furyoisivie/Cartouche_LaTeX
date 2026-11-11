// SPDX-License-Identifier: GPL-3.0-or-later
// Écran Réglages (SET-03, planche 3) : onglet d'éditeur, navigation par catégories, recherche (libellé,
// description, clé), portées Utilisateur / Projet, filet --accent et "Rétablir" sur les valeurs modifiées,
// clé au survol. Chargé dynamiquement (UI-11).
import { For, Match, Show, Switch, createMemo, createSignal, onMount } from 'solid-js';
import { Icon } from '../components/Icon';
import { Checkbox, NumberInput, Select } from '../components/controls';
import { CATEGORIES, SETTINGS, projectAllowed, type CategoryId, type SettingDef } from './schema';
import { KeybindingsEditor } from './KeybindingsEditor';
import { ProvidersSection } from './ProvidersSection';
import { settings, setSetting } from '../state/settings';
import { project } from '../state/project';
import { notify } from '../state/notifications';
import type { IpcError, Settings, SettingsScope } from '../ipc/types';

function valueAt(key: keyof Settings, scope: SettingsScope): unknown {
  if (scope === 'project') {
    const p = settings.project as Record<string, unknown> | null;
    return p && key in p ? p[key] : settings.effective[key];
  }
  return settings.effective[key];
}
function modifiedAt(key: keyof Settings, scope: SettingsScope): boolean {
  const lvl = (scope === 'user' ? settings.user : settings.project) as Record<string, unknown> | null;
  return !!lvl && key in lvl && lvl[key] !== null && lvl[key] !== undefined;
}

function Control(props: { def: SettingDef; scope: SettingsScope }) {
  const v = () => valueAt(props.def.key, props.scope);
  const set = async (val: unknown) => {
    try {
      await setSetting(props.def.key, val as never, props.scope);
      if (props.def.restart) notify('info', 'Pris en compte au prochain démarrage.');
    } catch (e) {
      notify('error', (e as IpcError).message);
    }
  };
  const c = props.def.control;
  return (
    <Switch>
      <Match when={c.kind === 'select'}>
        <Select value={String(v())} options={(c as Extract<typeof c, { kind: 'select' }>).options} onChange={(x) => void set(x)} minWidth={220} />
      </Match>
      <Match when={c.kind === 'bool'}>
        <Checkbox checked={!!v()} onChange={(x) => void set(x)} />
      </Match>
      <Match when={c.kind === 'number'}>
        {(() => {
          const n = c as Extract<typeof c, { kind: 'number' }>;
          return <NumberInput value={(v() as number | null) ?? n.min} min={n.min} max={n.max} step={n.step} unit={n.unit} onChange={(x) => void set(x)} />;
        })()}
      </Match>
      <Match when={c.kind === 'text'}>
        {(() => {
          const t = c as Extract<typeof c, { kind: 'text' }>;
          return (
            <input class="field-in" classList={{ mono: !!t.mono }} style={{ width: '240px' }} value={(v() as string | null) ?? ''} placeholder={t.placeholder ?? ''}
              onChange={(e) => void set(t.nullable && !e.currentTarget.value ? null : e.currentTarget.value)} />
          );
        })()}
      </Match>
      <Match when={c.kind === 'json'}>
        <textarea class="field-in mono json-in" rows={3} value={JSON.stringify(v())}
          onChange={(e) => {
            try { void set(JSON.parse(e.currentTarget.value)); } catch { notify('warning', 'JSON invalide.'); }
          }} />
      </Match>
    </Switch>
  );
}

export default function SettingsTab() {
  const [cat, setCat] = createSignal<CategoryId>('compile');
  const [scope, setScope] = createSignal<SettingsScope>('user');
  const [q, setQ] = createSignal('');
  onMount(() => {
    if (location.hash === '#keybindings') {
      setCat('keys');
      history.replaceState(null, '', location.pathname + location.search);
    } else if (location.hash === '#providers') {
      setCat('providers');
      history.replaceState(null, '', location.pathname + location.search);
    }
  });
  const list = createMemo(() => {
    const s = q().trim().toLowerCase();
    return SETTINGS.filter((d) => (s ? `${d.label} ${d.desc ?? ''} ${d.key}`.toLowerCase().includes(s) : d.cat === cat()))
      .filter((d) => scope() === 'user' || projectAllowed(d.key));
  });
  const catLabel = () => CATEGORIES.find((c) => c.id === cat())?.label;
  return (
    <div class="set">
      <nav class="set-nav" aria-label="Catégories de réglages">
        <For each={CATEGORIES}>
          {(c) => (
            <button class="row" classList={{ cur: c.id === cat() && !q() }} onClick={() => { setCat(c.id); setQ(''); }}>
              <span class="t" classList={{ v1: !!c.v1 }}>{c.label}{c.v1 ? ' (v1)' : ''}</span>
            </button>
          )}
        </For>
      </nav>
      <div class="set-main">
        <div class="set-top">
          <label class="filter"><Icon name="search" size={13} /><input placeholder="Rechercher un réglage" value={q()} onInput={(e) => setQ(e.currentTarget.value)} /></label>
          <div class="scope" role="tablist">
            <button classList={{ on: scope() === 'user' }} role="tab" aria-selected={scope() === 'user'} onClick={() => setScope('user')}>Utilisateur</button>
            <button classList={{ on: scope() === 'project' }} role="tab" aria-selected={scope() === 'project'} disabled={!project.info} title={project.info ? `.cartouche/settings.json de ${project.info.name}` : 'Aucun projet ouvert'} onClick={() => setScope('project')}>Projet</button>
          </div>
        </div>
        <div class="set-list">
          <Show when={!q() && cat() === 'keys'}>
            <h4>Raccourcis</h4>
            <For each={list()}>{(d) => <Row def={d} scope={scope()} />}</For>
            <KeybindingsEditor />
          </Show>
          <Show when={!q() && cat() === 'providers'}>
            <ProvidersSection />
          </Show>
          <Show when={!q() && (cat() === 'agents' || cat() === 'kb')}>
            <h4>{catLabel()} (v1)</h4>
            <p class="set-v1">{cat() === 'agents'
              ? 'Serveur MCP embarqué, pont IDE Claude Code et configuration de Codex arrivent en v1. Les profils Claude Code et Codex du terminal fonctionnent déjà : ils utilisent la connexion propre de chaque outil.'
              : 'Base de connaissances (fichiers .cwl, iker.sty, projets passés, snippets) : prévue en v1.'}</p>
          </Show>
          <Show when={q() || (cat() !== 'keys' && cat() !== 'agents' && cat() !== 'kb' && cat() !== 'providers')}>
            <h4>{q() ? `Résultats pour « ${q()} »` : catLabel()}</h4>
            <For each={list()} fallback={<p class="set-v1">Aucun réglage{scope() === 'project' ? ' de ce type au niveau projet' : ''}.</p>}>
              {(d) => <Row def={d} scope={scope()} />}
            </For>
          </Show>
        </div>
      </div>
    </div>
  );
}

function Row(props: { def: SettingDef; scope: SettingsScope }) {
  const mod = () => modifiedAt(props.def.key, props.scope);
  return (
    <div class="srow" classList={{ mod: mod() }}>
      <div>
        <div class="lab">{props.def.label}<Show when={props.def.restart}> <span class="dim">(redémarrage)</span></Show></div>
        <Show when={props.def.desc}><div class="desc">{props.def.desc}</div></Show>
        <div class="key">{props.def.key}</div>
      </div>
      <div class="ctl">
        <Show when={mod()}><button class="reset" onClick={() => void setSetting(props.def.key, null, props.scope)}>Rétablir</button></Show>
        <Control def={props.def} scope={props.scope} />
      </div>
    </div>
  );
}
