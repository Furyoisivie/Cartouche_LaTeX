// SPDX-License-Identifier: GPL-3.0-or-later
// Section Réglages « Fournisseurs d'IA » (Palier 1b) : liste des fournisseurs (libellé, type, hôte,
// actif, clé présente), ajout / édition / suppression, champ clé API masquée (jamais réaffichée) et
// bouton « Tester » (provider_models). Esthétique des Réglages : angles nets, filets, pas d'encadré arrondi.
import { For, Show, createMemo, createSignal, onMount } from 'solid-js';
import { Checkbox, Select } from '../components/controls';
import { Icon } from '../components/Icon';
import { confirmDialog } from '../components/Dialog';
import { notify } from '../state/notifications';
import {
  fetchProviderModels, loadProviders, providers, removeProvider, setProviderKey, upsertProvider,
} from '../state/providers';
import { QuickConnect } from './QuickConnect';
import type { IpcError, ModelInfo, ProviderInfo, ProviderKind } from '../ipc/types';

const KIND_LABEL: Record<ProviderKind, string> = {
  ollama: 'Ollama local', openaiCompat: 'Compatible OpenAI', anthropic: 'Anthropic',
};
const KIND_OPTIONS: { value: ProviderKind; label: string }[] = [
  { value: 'ollama', label: 'Ollama local' },
  { value: 'openaiCompat', label: 'Compatible OpenAI' },
  { value: 'anthropic', label: 'Anthropic' },
];

interface Draft { id: string | null; kind: ProviderKind; label: string; baseUrl: string; defaultModel: string; enabled: boolean; }
const DEFAULT_URL: Record<ProviderKind, string> = {
  ollama: 'http://127.0.0.1:11434', openaiCompat: 'https://api.exemple.test/v1', anthropic: 'https://api.anthropic.com',
};
function blankDraft(): Draft {
  return { id: null, kind: 'openaiCompat', label: '', baseUrl: DEFAULT_URL.openaiCompat, defaultModel: '', enabled: true };
}
function slugId(label: string): string {
  const base = label.toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '') || 'fournisseur';
  return `${base}-${Math.random().toString(36).slice(2, 6)}`;
}

export function ProvidersSection() {
  const [draft, setDraft] = createSignal<Draft | null>(null);
  const [keyInput, setKeyInput] = createSignal('');
  const [busy, setBusy] = createSignal(false);
  // Résultat du dernier test, par id de fournisseur.
  const [test, setTest] = createSignal<{ id: string; ok: boolean; models: ModelInfo[]; error: string | null } | null>(null);

  onMount(() => { if (!providers.loaded) void loadProviders(); });

  const isRemoteKind = (k: ProviderKind) => k !== 'ollama';
  const editing = createMemo(() => draft());

  const startAdd = () => { setDraft(blankDraft()); setKeyInput(''); };
  const startEdit = (p: ProviderInfo) => {
    setDraft({ id: p.id, kind: p.kind, label: p.label, baseUrl: p.baseUrl, defaultModel: p.defaultModel ?? '', enabled: p.enabled });
    setKeyInput('');
  };
  const cancel = () => { setDraft(null); setKeyInput(''); };

  const save = async () => {
    const d = draft();
    if (!d) return;
    if (!d.label.trim()) { notify('warning', 'Indiquez un libellé.'); return; }
    if (isRemoteKind(d.kind) && !/^https?:\/\//.test(d.baseUrl.trim())) { notify('warning', "L'URL de base doit commencer par http:// ou https://."); return; }
    setBusy(true);
    try {
      const id = d.id ?? slugId(d.label);
      await upsertProvider({ id, kind: d.kind, label: d.label.trim(), baseUrl: d.baseUrl.trim(), enabled: d.enabled, defaultModel: d.defaultModel.trim() || null });
      // La clé est posée séparément (jamais dans provider_upsert).
      if (isRemoteKind(d.kind) && keyInput().trim()) await setProviderKey(id, keyInput().trim());
      notify('success', d.id ? 'Fournisseur mis à jour.' : 'Fournisseur ajouté.');
      cancel();
    } catch (e) {
      notify('error', (e as IpcError).message);
    } finally {
      setBusy(false);
    }
  };

  const toggleEnabled = async (p: ProviderInfo, enabled: boolean) => {
    try {
      await upsertProvider({ id: p.id, kind: p.kind, label: p.label, baseUrl: p.baseUrl, enabled, defaultModel: p.defaultModel });
    } catch (e) {
      notify('error', (e as IpcError).message);
    }
  };

  const remove = async (p: ProviderInfo) => {
    if (!(await confirmDialog('Supprimer le fournisseur', `Supprimer « ${p.label} » et sa clé API enregistrée ?`, 'Supprimer'))) return;
    try {
      await removeProvider(p.id);
      if (test()?.id === p.id) setTest(null);
      notify('success', 'Fournisseur supprimé.');
    } catch (e) {
      notify('error', (e as IpcError).message);
    }
  };

  const runTest = async (p: ProviderInfo) => {
    setTest({ id: p.id, ok: false, models: [], error: null });
    const r = await fetchProviderModels(p.id);
    setTest({ id: p.id, ...r });
  };

  const clearKey = async (id: string) => {
    try {
      await setProviderKey(id, '');
      notify('success', 'Clé API effacée.');
    } catch (e) {
      notify('error', (e as IpcError).message);
    }
  };

  return (
    <div class="prov">
      <h4>Fournisseurs d'IA</h4>
      <p class="set-v1">Le chat utilise Ollama en local par défaut. Associez OpenAI ou Anthropic en un clic ci-dessous, ou ajoutez un fournisseur personnalisé dans la liste. Les clés API sont stockées dans le gestionnaire d'identifiants du système, jamais en clair ni réaffichées.</p>

      <QuickConnect />

      <table class="kb-table prov-table">
        <thead>
          <tr><th>Fournisseur</th><th>Type</th><th>Hôte</th><th>Actif</th><th>Clé</th><th class="prov-acts-h"></th></tr>
        </thead>
        <tbody>
          <For each={providers.list} fallback={<tr><td colspan={6} class="set-v1">Aucun fournisseur.</td></tr>}>
            {(p) => (
              <>
                <tr>
                  <td>
                    <div class="prov-name">{p.label}<Show when={!p.isRemote}><span class="v1tag">local</span></Show></div>
                  </td>
                  <td class="kb-cat">{KIND_LABEL[p.kind]}</td>
                  <td class="prov-host mono">{p.baseUrl}</td>
                  <td><Checkbox checked={p.enabled} onChange={(v) => void toggleEnabled(p, v)} /></td>
                  <td>
                    <Show when={p.isRemote} fallback={<span class="prov-na">—</span>}>
                      <span classList={{ 'prov-key-on': p.hasKey, 'prov-key-off': !p.hasKey }}>{p.hasKey ? 'Oui' : 'Non'}</span>
                    </Show>
                  </td>
                  <td class="prov-acts">
                    <button class="lnk" onClick={() => void runTest(p)}>Tester</button>
                    <button class="lnk" onClick={() => startEdit(p)}>Modifier</button>
                    <Show when={p.isRemote}>
                      <button class="lnk danger" onClick={() => void remove(p)}>Supprimer</button>
                    </Show>
                  </td>
                </tr>
                <Show when={test()?.id === p.id}>
                  <tr class="prov-test-row">
                    <td colspan={6}>
                      <Show when={!providers.modelsLoading[p.id]} fallback={<span class="prov-test-msg">Interrogation de {p.baseUrl}...</span>}>
                        <Show when={test()!.error}
                          fallback={
                            <Show when={test()!.models.length}
                              fallback={<span class="prov-test-msg warn"><Icon name="alert" size={12} /> Aucun modèle proposé par ce fournisseur.</span>}>
                              <div class="prov-models">
                                <span class="prov-test-msg ok"><Icon name="check" size={12} /> {test()!.models.length} modèle(s) :</span>
                                <For each={test()!.models}>{(m) => <span class="prov-model-chip mono">{m.name}</span>}</For>
                              </div>
                            </Show>
                          }>
                          <span class="prov-test-msg err"><Icon name="alert" size={12} /> {test()!.error}</span>
                        </Show>
                      </Show>
                    </td>
                  </tr>
                </Show>
              </>
            )}
          </For>
        </tbody>
      </table>

      <Show when={!editing()}>
        <button class="btn prov-add" onClick={startAdd}><Icon name="plus" size={13} /> Ajouter un fournisseur</button>
      </Show>

      <Show when={editing()}>
        {(d) => (
          <div class="prov-form">
            <div class="prov-form-h">{d().id ? 'Modifier le fournisseur' : 'Nouveau fournisseur'}</div>
            <div class="prov-grid">
              <label class="prov-f">
                <span>Libellé</span>
                <input class="field-in" value={d().label} placeholder="Mon fournisseur" onInput={(e) => setDraft({ ...d(), label: e.currentTarget.value })} />
              </label>
              <label class="prov-f">
                <span>Type</span>
                <Select<ProviderKind> value={d().kind} options={KIND_OPTIONS} minWidth={200}
                  onChange={(k) => setDraft({ ...d(), kind: k, baseUrl: d().baseUrl.trim() && d().baseUrl !== DEFAULT_URL[d().kind] ? d().baseUrl : DEFAULT_URL[k] })} />
              </label>
              <label class="prov-f prov-f-wide">
                <span>URL de base</span>
                <input class="field-in mono" value={d().baseUrl} placeholder={DEFAULT_URL[d().kind]} onInput={(e) => setDraft({ ...d(), baseUrl: e.currentTarget.value })} />
              </label>
              <label class="prov-f">
                <span>Modèle par défaut</span>
                <input class="field-in mono" value={d().defaultModel} placeholder={d().kind === 'anthropic' ? 'claude-sonnet-4-5' : 'gpt-4o-mini'} onInput={(e) => setDraft({ ...d(), defaultModel: e.currentTarget.value })} />
              </label>
              <label class="prov-f prov-f-chk">
                <Checkbox checked={d().enabled} onChange={(v) => setDraft({ ...d(), enabled: v })} label="Actif" />
              </label>
              <Show when={d().kind !== 'ollama'}>
                <label class="prov-f prov-f-wide">
                  <span>Clé API <span class="prov-key-note">(jamais réaffichée)</span></span>
                  <div class="prov-key-row">
                    <input class="field-in mono" type="password" autocomplete="off" value={keyInput()} placeholder={d().id ? '•••••••• (laisser vide pour conserver)' : 'Coller la clé'} onInput={(e) => setKeyInput(e.currentTarget.value)} />
                    <Show when={d().id}>
                      <button class="btn" type="button" onClick={() => void clearKey(d().id!)}>Effacer la clé</button>
                    </Show>
                  </div>
                </label>
              </Show>
            </div>
            <div class="prov-form-f">
              <button class="btn primary" disabled={busy()} onClick={() => void save()}>{d().id ? 'Enregistrer' : 'Ajouter'}</button>
              <button class="btn" disabled={busy()} onClick={cancel}>Annuler</button>
            </div>
          </div>
        )}
      </Show>
    </div>
  );
}
