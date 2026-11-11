// SPDX-License-Identifier: GPL-3.0-or-later
// Fournisseurs d'IA (Palier 1b) : liste des fournisseurs, gestion des clés (jamais relues), modèles
// distants, fournisseur actif pour le chat et consentement d'envoi distant mémorisé par fournisseur.
import { createStore, produce } from 'solid-js/store';
import * as ipc from '../ipc/commands';
import type { IpcError, ModelInfo, ProviderInfo, ProviderUpsertReq } from '../ipc/types';

interface ProviderState {
  list: ProviderInfo[];
  loaded: boolean;
  /** Fournisseur actif dans le chat. */
  selectedId: string | null;
  /** Modèles distants en cache par id de fournisseur. */
  models: Record<string, ModelInfo[]>;
  modelsError: Record<string, string | null>;
  modelsLoading: Record<string, boolean>;
  /** Modèle choisi par fournisseur. */
  selectedModel: Record<string, string | null>;
}

const [providers, setProviders] = createStore<ProviderState>({
  list: [], loaded: false, selectedId: null, models: {}, modelsError: {}, modelsLoading: {}, selectedModel: {},
});
export { providers };

// ------------------------------------------------------------------ consentement d'envoi distant
const CONSENT_KEY = 'cartouche:egress-consent';
function readConsent(): Set<string> {
  try {
    const raw = window.localStorage.getItem(CONSENT_KEY);
    return new Set(raw ? (JSON.parse(raw) as string[]) : []);
  } catch {
    return new Set();
  }
}
export function hasEgressConsent(id: string): boolean {
  return readConsent().has(id);
}
export function grantEgressConsent(id: string): void {
  try {
    const s = readConsent();
    s.add(id);
    window.localStorage.setItem(CONSENT_KEY, JSON.stringify([...s]));
  } catch {
    /* stockage indisponible : le consentement sera redemandé */
  }
}

// ------------------------------------------------------------------ accès dérivés
export function providerById(id: string | null | undefined): ProviderInfo | null {
  if (!id) return null;
  return providers.list.find((p) => p.id === id) ?? null;
}
/** Fournisseur actif : le sélectionné, sinon le premier local, sinon le premier de la liste. */
export function activeProvider(): ProviderInfo | null {
  return (
    providerById(providers.selectedId) ??
    providers.list.find((p) => !p.isRemote) ??
    providers.list[0] ??
    null
  );
}
export const isRemoteActive = (): boolean => !!activeProvider()?.isRemote;
export const remoteProviders = (): ProviderInfo[] => providers.list.filter((p) => p.isRemote);

/** Modèles (rôle chat) du fournisseur actif distant ; vide pour le local (voir l'assistant Ollama). */
export function activeRemoteModels(): ModelInfo[] {
  const p = activeProvider();
  if (!p || !p.isRemote) return [];
  return (providers.models[p.id] ?? []).filter((m) => m.roles.includes('chat'));
}
export function activeRemoteModel(): string | null {
  const p = activeProvider();
  if (!p || !p.isRemote) return null;
  const chosen = providers.selectedModel[p.id] ?? p.defaultModel;
  const list = activeRemoteModels();
  if (chosen && list.some((m) => m.name === chosen)) return chosen;
  return list[0]?.name ?? chosen ?? null;
}
export function activeRemoteModelsError(): string | null {
  const p = activeProvider();
  return p ? providers.modelsError[p.id] ?? null : null;
}

// ------------------------------------------------------------------ actions
export async function loadProviders(): Promise<void> {
  try {
    const list = await ipc.providerList();
    setProviders(produce((s) => {
      s.list = list;
      s.loaded = true;
      if (!s.selectedId || !list.some((p) => p.id === s.selectedId)) {
        s.selectedId = (list.find((p) => !p.isRemote) ?? list[0])?.id ?? null;
      }
    }));
  } catch (e) {
    const { notify } = await import('./notifications');
    notify('error', (e as IpcError).message);
  }
}

export async function upsertProvider(req: ProviderUpsertReq): Promise<ProviderInfo | null> {
  const info = await ipc.providerUpsert(req);
  await loadProviders();
  return info;
}

export async function removeProvider(id: string): Promise<void> {
  await ipc.providerRemove({ id });
  setProviders(produce((s) => {
    delete s.models[id];
    delete s.modelsError[id];
    delete s.modelsLoading[id];
    delete s.selectedModel[id];
    if (s.selectedId === id) s.selectedId = null;
  }));
  await loadProviders();
}

export async function setProviderKey(id: string, key: string): Promise<void> {
  await ipc.providerSetKey({ id, key });
  await loadProviders();
}

/** Interroge provider_models et met en cache le résultat (ou l'erreur). */
export async function fetchProviderModels(id: string): Promise<{ ok: boolean; models: ModelInfo[]; error: string | null }> {
  setProviders('modelsLoading', id, true);
  try {
    const models = await ipc.providerModels({ id });
    setProviders(produce((s) => {
      s.models[id] = models;
      s.modelsError[id] = null;
      s.modelsLoading[id] = false;
      const chat = models.filter((m) => m.roles.includes('chat'));
      if (!s.selectedModel[id] || !chat.some((m) => m.name === s.selectedModel[id])) {
        const info = s.list.find((p) => p.id === id);
        s.selectedModel[id] = (info?.defaultModel && chat.some((m) => m.name === info.defaultModel) ? info.defaultModel : chat[0]?.name) ?? null;
      }
    }));
    return { ok: true, models, error: null };
  } catch (e) {
    const msg = (e as IpcError).message;
    setProviders(produce((s) => {
      s.modelsError[id] = msg;
      s.modelsLoading[id] = false;
    }));
    return { ok: false, models: [], error: msg };
  }
}

export function selectProvider(id: string): void {
  setProviders('selectedId', id);
  const p = providerById(id);
  if (p?.isRemote && !providers.models[id] && p.hasKey && !providers.modelsLoading[id]) {
    void fetchProviderModels(id);
  }
}
export function selectRemoteModel(id: string, name: string): void {
  setProviders('selectedModel', id, name);
}
