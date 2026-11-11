// SPDX-License-Identifier: GPL-3.0-or-later
// Panneau assistant (UX 3.8, 6.7) : en-tête (titre, fournisseur, modèle, historique, nouvelle conversation),
// transcription, saisie ; états vides (IA désactivée, Ollama hors ligne, absent, sans modèle, fournisseur distant).
import { Match, Show, Switch, createEffect, onMount } from 'solid-js';
import { Icon } from '../components/Icon';
import { EmptyState } from '../components/controls';
import { ModelPicker } from './ModelPicker';
import { ProviderPicker } from './ProviderPicker';
import { Transcript } from './Transcript';
import { Composer } from './Composer';
import { openHistoryMenu } from './history';
import { loadMarkdown } from './markdown';
import { ai, chatModels, newConversation, pull, refreshModels, refreshStatus, startServer } from '../state/assistant';
import {
  activeProvider, activeRemoteModels, fetchProviderModels, isRemoteActive, loadProviders, providers,
} from '../state/providers';
import { S, setSetting } from '../state/settings';
import { titleWithKey } from '../keyboard/dispatcher';
import { openLink } from '../util/links';
import { promptDialog } from '../components/Dialog';
import { openSpecialTab, SETTINGS_TAB } from '../state/editors';

function openProviderSettings(): void {
  try { location.hash = 'providers'; } catch { /* ignoré */ }
  openSpecialTab(SETTINGS_TAB);
}

/** États vides propres à un fournisseur distant (sans clé, hôte injoignable, aucun modèle). */
function EmptyRemote() {
  const p = () => activeProvider()!;
  const err = () => providers.modelsError[p().id] ?? null;
  return (
    <Switch>
      <Match when={!p().enabled}>
        <EmptyState title={`« ${p().label} » est désactivé.`} detail="Activez ce fournisseur pour l'utiliser dans le chat."
          actions={[{ label: 'Ouvrir les réglages', primary: true, run: openProviderSettings }]} />
      </Match>
      <Match when={!p().hasKey}>
        <EmptyState title="Clé API requise." detail={`Aucune clé enregistrée pour « ${p().label} ».`}
          actions={[{ label: 'Ajouter une clé API', primary: true, run: openProviderSettings }]} />
      </Match>
      <Match when={providers.modelsLoading[p().id]}>
        <EmptyState title="Chargement des modèles..." detail={p().baseUrl} />
      </Match>
      <Match when={err()}>
        <EmptyState title="Fournisseur injoignable." detail={err()!}
          actions={[
            { label: 'Réessayer', primary: true, run: () => void fetchProviderModels(p().id) },
            { label: 'Réglages du fournisseur', run: openProviderSettings },
          ]} />
      </Match>
      <Match when={!activeRemoteModels().length}>
        <EmptyState title="Aucun modèle disponible." detail={`« ${p().label} » n'a renvoyé aucun modèle.`}
          actions={[{ label: 'Actualiser la liste', primary: true, run: () => void fetchProviderModels(p().id) }]} />
      </Match>
    </Switch>
  );
}

function Empty() {
  const host = () => S('ai.ollamaHost').replace(/^https?:\/\//, '');
  return (
    <Switch>
      <Match when={!S('ai.enabled')}>
        <EmptyState title="L'IA locale est désactivée." detail="La compilation, le PDF et le terminal fonctionnent normalement."
          actions={[{ label: "Activer l'IA locale", primary: true, run: () => void setSetting('ai.enabled', true) }]} />
      </Match>
      <Match when={isRemoteActive()}>
        <EmptyRemote />
      </Match>
      <Match when={ai.status?.state === 'starting'}>
        <EmptyState title="Démarrage d'Ollama..." detail={`En attente de ${host()}.`} />
      </Match>
      <Match when={ai.status?.state === 'notInstalled'}>
        <EmptyState title={`Ollama ne répond pas sur ${host()}.`} detail="Ollama n'est pas installé sur ce PC."
          actions={[{ label: 'Installer Ollama', primary: true, run: () => void openLink('https://ollama.com/download') }, { label: "Changer d'hôte", run: () => void changeHost() }]} />
      </Match>
      <Match when={!ai.status || ai.status.state === 'offline'}>
        <EmptyState title={`Ollama ne répond pas sur ${host()}.`}
          actions={[
            { label: 'Démarrer ollama serve', primary: true, run: () => void startServer() },
            { label: "Changer d'hôte", run: () => void changeHost() },
            { label: 'Installer Ollama', run: () => void openLink('https://ollama.com/download') },
          ]} />
      </Match>
      <Match when={!chatModels().length}>
        <EmptyState title="Aucun modèle de chat installé."
          actions={[
            { label: 'Télécharger qwen3.5:4b (2,6 Go)', primary: true, run: () => void pull('qwen3.5:4b') },
            { label: 'Télécharger qwen3.5:9b (5,4 Go)', run: () => void pull('qwen3.5:9b') },
            { label: 'Choisir un autre modèle', run: () => void refreshModels() },
          ]} />
      </Match>
    </Switch>
  );
}
async function changeHost() {
  const h = await promptDialog("Hôte d'Ollama", 'Adresse du serveur Ollama :', S('ai.ollamaHost'));
  if (h) {
    await setSetting('ai.ollamaHost', h);
    void refreshStatus(true);
  }
}

export function AssistantPanel(props: { asTab?: boolean }) {
  onMount(() => {
    void loadMarkdown();
    if (S('ai.enabled') && !ai.status) void refreshStatus(true);
    if (!providers.loaded) void loadProviders();
  });
  // Charge les modèles du fournisseur distant actif dès qu'il a une clé.
  createEffect(() => {
    const p = activeProvider();
    if (p?.isRemote && p.enabled && p.hasKey && !providers.models[p.id] && !providers.modelsLoading[p.id]) {
      void fetchProviderModels(p.id);
    }
  });
  const localReady = () => ai.status?.state === 'online' && chatModels().length > 0;
  const remoteReady = () => {
    const p = activeProvider();
    return !!p?.isRemote && p.enabled && p.hasKey && activeRemoteModels().length > 0;
  };
  const ready = () => S('ai.enabled') && (isRemoteActive() ? remoteReady() : localReady());
  const Head = () => (
    <>
      <Show when={S('ai.enabled')}><ProviderPicker /></Show>
      <Show when={ready()}><ModelPicker /></Show>
    </>
  );
  return (
    <section class="chat" classList={{ tab: !!props.asTab }} aria-label="Assistant" data-zone="assistant">
      <Show when={!props.asTab}>
        <div class="phead"><span class="ttl">Assistant</span><span class="grow" />
          <Head />
          <button class="ibtn" title="Historique" onClick={(e) => void openHistoryMenu(e.currentTarget)}><Icon name="history" size={14} /></button>
          <button class="ibtn" title={titleWithKey('Nouvelle conversation', 'ai.newConversation')} onClick={() => newConversation()}><Icon name="plus" size={14} /></button>
        </div>
      </Show>
      <Show when={props.asTab}>
        <div class="chat-subhead">
          <Head />
          <span class="grow" />
          <button class="ibtn" title="Historique" onClick={(e) => void openHistoryMenu(e.currentTarget)}><Icon name="history" size={14} /></button>
          <button class="ibtn" title={titleWithKey('Nouvelle conversation', 'ai.newConversation')} onClick={() => newConversation()}><Icon name="plus" size={14} /></button>
        </div>
      </Show>
      <Show when={ready() || ai.turns.length} fallback={<div class="chat-empty"><Empty /></div>}>
        <Show when={!ready()}><div class="chat-banner"><Empty /></div></Show>
        <Transcript />
      </Show>
      <Composer />
    </section>
  );
}
