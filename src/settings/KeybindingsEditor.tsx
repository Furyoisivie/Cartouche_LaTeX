// SPDX-License-Identifier: GPL-3.0-or-later
// Éditeur de raccourcis (KEY-05) : recherche par action ou par combinaison saisie, conflits en --warn avec
// l'action concurrente et sa portée, accords à deux temps, rétablissement par entrée, import/export JSON.
import { For, Show, createMemo, createSignal } from 'solid-js';
import { Icon } from '../components/Icon';
import { Select } from '../components/controls';
import type { KeybindingOverride, KeyScope } from '../ipc/types';
import * as ipc from '../ipc/commands';
import { app, setApp } from '../state/app';
import { setSetting, S } from '../state/settings';
import { allCommands, getCommand } from '../palette/commandRegistry';
import { computeBindings, currentBindings, setBindings } from '../keyboard/dispatcher';
import { TEXSTUDIO_BINDINGS } from '../keyboard/defaults.texstudio';
import { vscodeBindings } from '../keyboard/defaults.vscode';
import { comboOf, isModifierOnly } from '../keyboard/keymap';
import { comboLabel } from '../keyboard/labels';
import { notify } from '../state/notifications';
import { isMock } from '../ipc/transport';
import { promptDialog } from '../components/Dialog';

const SCOPE_LABEL: Record<KeyScope, string> = {
  global: 'global', editor: 'éditeur', pdf: 'PDF', terminal: 'terminal', chat: 'assistant', list: 'liste', diff: 'diff', completion: 'complétion', outline: 'structure',
};

async function saveOverrides(overrides: KeybindingOverride[]) {
  const file = { version: 1 as const, profile: S('keyboard.profile'), overrides };
  await ipc.keybindingsSet(file);
  setApp('keybindings', file);
  setBindings(computeBindings(file.profile, overrides, S('keyboard.keepTexstudioFormatting')));
}

export function KeybindingsEditor() {
  const [filter, setFilter] = createSignal('');
  const [byKey, setByKey] = createSignal<string | null>(null);
  const [recording, setRecording] = createSignal<string | null>(null);
  const [pendingChord, setPendingChord] = createSignal<string | null>(null);
  const defaults = () => (S('keyboard.profile') === 'vscode' ? vscodeBindings(S('keyboard.keepTexstudioFormatting')) : TEXSTUDIO_BINDINGS);
  const rows = createMemo(() => {
    const binds = currentBindings();
    const cmdIds = new Set([...binds.map((b) => b.command), ...allCommands().filter((c) => !c.hidden).map((c) => c.id)]);
    const f = filter().toLowerCase();
    const k = byKey();
    return [...cmdIds]
      .map((id) => {
        const c = getCommand(id);
        const bs = binds.filter((b) => b.command === id);
        return { id, title: c?.title ?? id, category: c?.category ?? (id.startsWith('v1.') ? 'v1' : ''), binds: bs, v1: id.startsWith('v1.'), overridden: app.keybindings.overrides.some((o) => o.command === id) };
      })
      .filter((r) => (!f || r.title.toLowerCase().includes(f) || r.id.includes(f)) && (!k || r.binds.some((b) => b.key === k)))
      .sort((a, b) => a.category.localeCompare(b.category) || a.title.localeCompare(b.title));
  });
  const conflicts = (key: string, when: KeyScope, id: string) => currentBindings().filter((b) => b.key === key && b.when === when && b.command !== id);

  const record = (id: string, chordMode = false) => {
    setRecording(id);
    setPendingChord(null);
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (isModifierOnly(e)) return;
      if (e.key === 'Escape' && !e.ctrlKey && !e.altKey) return finish(null);
      const c = comboOf(e);
      const first = pendingChord();
      if (!first && (e.ctrlKey || e.altKey) && chordMode) {
        setPendingChord(c);
        return;
      }
      finish(first ? `${first} ${c}` : c);
    };
    const finish = async (key: string | null) => {
      window.removeEventListener('keydown', onKey, { capture: true });
      setRecording(null);
      setPendingChord(null);
      if (key === null) return;
      const when = currentBindings().find((b) => b.command === id)?.when ?? defaults().find((b) => b.command === id)?.when ?? 'global';
      const others = app.keybindings.overrides.filter((o) => o.command !== id);
      await saveOverrides([...others, { command: id, key, when }]);
      const cf = conflicts(key, when, id);
      if (cf.length) notify('warning', `${comboLabel(key)} est aussi utilisé par « ${getCommand(cf[0].command)?.title ?? cf[0].command} » (portée ${SCOPE_LABEL[cf[0].when]}).`);
    };
    window.addEventListener('keydown', onKey, { capture: true });
  };
  const reset = async (id: string) => saveOverrides(app.keybindings.overrides.filter((o) => o.command !== id));
  const remove = async (id: string) => {
    const when = currentBindings().find((b) => b.command === id)?.when ?? 'global';
    await saveOverrides([...app.keybindings.overrides.filter((o) => o.command !== id), { command: id, key: null, when }]);
  };
  const exportFile = async () => {
    if (isMock()) {
      await navigator.clipboard?.writeText(JSON.stringify(app.keybindings, null, 2)).catch(() => undefined);
      return notify('info', 'Backend simulé : keybindings.json copié dans le presse-papiers.');
    }
    const d = await import('@tauri-apps/plugin-dialog');
    const path = await d.save({ defaultPath: 'keybindings.json', filters: [{ name: 'JSON', extensions: ['json'] }] });
    if (path) await ipc.keybindingsExport({ path }).catch((e) => notify('error', e.message));
  };
  const importFile = async () => {
    let path: string | null = null;
    if (isMock()) path = await promptDialog('Importer des raccourcis', 'Chemin du fichier keybindings.json :', 'C:\\Users\\iker\\keybindings.json');
    else {
      const d = await import('@tauri-apps/plugin-dialog');
      const r = await d.open({ filters: [{ name: 'JSON', extensions: ['json'] }] });
      path = typeof r === 'string' ? r : null;
    }
    if (!path) return;
    try {
      const f = await ipc.keybindingsImport({ path });
      setApp('keybindings', f);
      await setSetting('keyboard.profile', f.profile);
      setBindings(computeBindings(f.profile, f.overrides, S('keyboard.keepTexstudioFormatting')));
    } catch (e) {
      notify('error', (e as { message: string }).message);
    }
  };
  return (
    <div class="kb-editor" id="keybindings">
      <div class="kb-top">
        <label class="filter"><Icon name="search" size={13} /><input placeholder="Rechercher une action" value={filter()} onInput={(e) => setFilter(e.currentTarget.value)} /></label>
        <button class="btn" classList={{ on: !!byKey() }} title="Appuyez sur une combinaison pour la retrouver" onClick={() => {
          if (byKey()) return setByKey(null);
          const h = (e: KeyboardEvent) => { if (isModifierOnly(e)) return; e.preventDefault(); e.stopPropagation(); setByKey(comboOf(e)); window.removeEventListener('keydown', h, { capture: true }); };
          window.addEventListener('keydown', h, { capture: true });
          setByKey('…');
        }}>{byKey() ? `Touche : ${byKey() === '…' ? 'appuyez...' : comboLabel(byKey()!)}` : 'Rechercher par touche'}</button>
        <span class="grow" />
        <Select value={S('keyboard.profile')} options={[{ value: 'texstudio', label: 'Profil TeXstudio' }, { value: 'vscode', label: 'Profil VS Code / Overleaf' }]}
          onChange={async (v) => { await setSetting('keyboard.profile', v); await saveOverrides(app.keybindings.overrides); }} />
        <button class="btn" onClick={() => void importFile()}>Importer</button>
        <button class="btn" onClick={() => void exportFile()}>Exporter</button>
      </div>
      <table class="kb-table">
        <thead><tr><th>Action</th><th>Raccourci</th><th>Portée</th><th /></tr></thead>
        <tbody>
          <For each={rows()}>
            {(r) => (
              <tr classList={{ mod: r.overridden, v1: r.v1 }}>
                <td><span class="kb-cat">{r.category}</span> {r.title}<Show when={r.v1}> <span class="v1tag">v1</span></Show></td>
                <td>
                  <Show when={recording() === r.id} fallback={
                    <For each={r.binds} fallback={<span class="dim">aucun</span>}>
                      {(b) => {
                        const cf = () => conflicts(b.key, b.when, r.id).filter((x) => !x.command.startsWith('v1.') || r.v1);
                        return (
                          <span class="kb-key" classList={{ conflict: cf().length > 0 }} title={cf().length ? `Conflit avec « ${getCommand(cf()[0].command)?.title ?? cf()[0].command} » (${SCOPE_LABEL[cf()[0].when]})` : undefined}>
                            <kbd>{comboLabel(b.key)}</kbd>
                            <Show when={cf().length}><span class="cf">conflit : {getCommand(cf()[0].command)?.title ?? cf()[0].command}</span></Show>
                          </span>
                        );
                      }}
                    </For>
                  }>
                    <span class="recording">{pendingChord() ? `${comboLabel(pendingChord()!)}, seconde touche...` : 'Appuyez sur la combinaison (Échap : annuler)'}</span>
                  </Show>
                </td>
                <td class="dim">{r.binds[0] ? SCOPE_LABEL[r.binds[0].when] : ''}</td>
                <td class="kb-acts">
                  <Show when={!r.v1}>
                    <button class="lnk" onClick={() => record(r.id)}>Modifier</button>
                    <button class="lnk" title="Raccourci à deux temps (ex. Ctrl+M, Ctrl+A)" onClick={() => record(r.id, true)}>Accord</button>
                    <Show when={r.binds.length}><button class="lnk" onClick={() => void remove(r.id)}>Supprimer</button></Show>
                    <Show when={r.overridden}><button class="reset" onClick={() => void reset(r.id)}>Rétablir</button></Show>
                  </Show>
                </td>
              </tr>
            )}
          </For>
        </tbody>
      </table>
    </div>
  );
}
