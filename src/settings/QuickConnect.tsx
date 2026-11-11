// SPDX-License-Identifier: GPL-3.0-or-later
// Assistant de connexion fournisseur (Palier 1c). Deux cartes OpenAI et Anthropic : clic
// « Connecter » ouvre le tableau de bord du fournisseur dans le navigateur, puis demande
// la clé API dans un dialogue masqué, teste immédiatement (provider_models) et stocke
// (keyring OS). Pas de nouveau contrat IPC : réutilise provider_upsert, provider_set_key,
// provider_models et provider_remove.
import { Show, createMemo } from 'solid-js';
import { Icon } from '../components/Icon';
import { confirmDialog, secretDialog } from '../components/Dialog';
import { notify } from '../state/notifications';
import {
  fetchProviderModels, providers, removeProvider, setProviderKey, upsertProvider,
} from '../state/providers';
import { isMock } from '../ipc/transport';
import type { IpcError, ProviderKind } from '../ipc/types';

interface QuickProvider {
  id: string;
  kind: ProviderKind;
  label: string;
  baseUrl: string;
  defaultModel: string;
  dashboardUrl: string;
  signupUrl: string;
  howToCreate: string;
}

const QUICK: QuickProvider[] = [
  {
    id: 'openai',
    kind: 'openaiCompat',
    label: 'OpenAI',
    baseUrl: 'https://api.openai.com',
    defaultModel: 'gpt-4o-mini',
    dashboardUrl: 'https://platform.openai.com/api-keys',
    signupUrl: 'https://platform.openai.com/signup',
    howToCreate: '« Create new secret key », nommez-la « Cartouche », copiez la valeur affichée (elle n\'est visible qu\'une fois) et collez-la ici.',
  },
  {
    id: 'anthropic',
    kind: 'anthropic',
    label: 'Anthropic',
    baseUrl: 'https://api.anthropic.com',
    defaultModel: 'claude-haiku-4-5',
    dashboardUrl: 'https://console.anthropic.com/settings/keys',
    signupUrl: 'https://console.anthropic.com/signup',
    howToCreate: '« Create Key », nommez-la « Cartouche », copiez la clé puis collez-la ici.',
  },
];

async function openDashboard(url: string): Promise<void> {
  if (isMock()) {
    window.open(url, '_blank', 'noopener');
    return;
  }
  // Ne passe pas par openLink() : on veut ouvrir sans confirmation supplémentaire, le clic sur
  // « Connecter » vaut déjà consentement explicite pour aller sur le tableau de bord du fournisseur.
  const { openUrl } = await import('@tauri-apps/plugin-opener');
  await openUrl(url);
}

export function QuickConnect() {
  const existing = (id: string) => providers.list.find((p) => p.id === id) ?? null;
  const isConnected = (id: string) => {
    const e = existing(id);
    return !!e && e.hasKey;
  };

  const connect = async (q: QuickProvider): Promise<void> => {
    // Collision : un fournisseur existe déjà avec cet id mais une url différente.
    const prev = existing(q.id);
    if (prev && prev.baseUrl !== q.baseUrl) {
      const ok = await confirmDialog(
        `Remplacer le fournisseur « ${prev.label} » ?`,
        `Un fournisseur avec l'identifiant « ${q.id} » existe déjà vers ${prev.baseUrl}. Le remplacer par ${q.baseUrl} ?`,
        'Remplacer',
      );
      if (!ok) return;
    }
    try {
      await openDashboard(q.dashboardUrl);
    } catch (e) {
      notify('warning', `Ouverture du tableau de bord impossible : ${(e as Error).message ?? e}. Ouvrez ${q.dashboardUrl} manuellement.`);
    }
    const key = await secretDialog(
      `Coller la clé ${q.label}`,
      q.howToCreate,
      'Tester et connecter',
      q.label === 'OpenAI' ? 'sk-...' : 'sk-ant-...',
    );
    if (key === null) return; // annulé
    const trimmed = key.trim();
    if (!trimmed) {
      notify('warning', 'Aucune clé saisie.');
      return;
    }
    // Pose la configuration (une seule fois, même en cas d'édition).
    try {
      await upsertProvider({
        id: q.id,
        kind: q.kind,
        label: q.label,
        baseUrl: q.baseUrl,
        enabled: true,
        defaultModel: q.defaultModel,
      });
      await setProviderKey(q.id, trimmed);
    } catch (e) {
      notify('error', (e as IpcError).message ?? 'Échec de l\'enregistrement du fournisseur.');
      return;
    }
    // Test immédiat : si l'appel échoue, on retire la clé pour que l'état reste cohérent.
    const r = await fetchProviderModels(q.id);
    if (!r.ok) {
      try {
        await setProviderKey(q.id, '');
      } catch { /* on a déjà une erreur à montrer */ }
      notify('error', `Connexion ${q.label} refusée : ${r.error ?? 'inconnu'}`);
      return;
    }
    notify('success', `Compte ${q.label} associé (${r.models.length} modèle(s) détecté(s)).`);
  };

  const disconnect = async (q: QuickProvider): Promise<void> => {
    const ok = await confirmDialog(
      `Déconnecter ${q.label}`,
      `Supprimer la clé ${q.label} du trousseau et retirer le fournisseur de la liste ?`,
      'Déconnecter',
    );
    if (!ok) return;
    try {
      await removeProvider(q.id);
      notify('success', `${q.label} déconnecté.`);
    } catch (e) {
      notify('error', (e as IpcError).message ?? 'Échec de la déconnexion.');
    }
  };

  const recheck = async (q: QuickProvider): Promise<void> => {
    const r = await fetchProviderModels(q.id);
    if (r.ok) notify('success', `${q.label} répond (${r.models.length} modèle(s)).`);
    else notify('error', `${q.label} ne répond pas : ${r.error ?? 'inconnu'}`);
  };

  return (
    <div class="qc">
      <div class="qc-cards">
        {QUICK.map((q) => {
          const connected = createMemo(() => isConnected(q.id));
          const info = createMemo(() => existing(q.id));
          return (
            <section class="qc-card" aria-label={`Fournisseur ${q.label}`}>
              <header class="qc-head">
                <h5 class="qc-name">{q.label}</h5>
                <Show when={connected()}>
                  <span class="qc-badge-ok"><Icon name="check" size={12} /> Compte associé</span>
                </Show>
              </header>
              <p class="qc-meta mono">{q.baseUrl}</p>
              <p class="qc-meta">Modèle par défaut : <span class="mono">{info()?.defaultModel ?? q.defaultModel}</span></p>
              <Show when={!connected()}
                fallback={
                  <div class="qc-actions">
                    <button class="btn" type="button" onClick={() => void recheck(q)}>Revérifier</button>
                    <button class="btn danger" type="button" onClick={() => void disconnect(q)}>Déconnecter</button>
                  </div>
                }>
                <div class="qc-actions">
                  <button class="btn primary" type="button" onClick={() => void connect(q)}>Connecter {q.label}</button>
                  <a class="lnk" href={q.signupUrl} target="_blank" rel="noopener noreferrer">Je n'ai pas de compte</a>
                </div>
              </Show>
            </section>
          );
        })}
      </div>
    </div>
  );
}
