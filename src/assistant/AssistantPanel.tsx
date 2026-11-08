// SPDX-License-Identifier: GPL-3.0-or-later
// Panneau assistant (UX 3.8, 6.7) : en-tête (titre, modèle, historique, nouvelle conversation),
// transcription, saisie ; états vides (IA désactivée, Ollama hors ligne, absent, sans modèle).
import { Match, Show, Switch, onMount } from 'solid-js';
import { Icon } from '../components/Icon';
import { EmptyState } from '../components/controls';
import { ModelPicker } from './ModelPicker';
import { Transcript } from './Transcript';
import { Composer } from './Composer';
import { openHistoryMenu } from './history';
import { loadMarkdown } from './markdown';
import { ai, chatModels, newConversation, pull, refreshModels, refreshStatus, startServer } from '../state/assistant';
import { S, setSetting } from '../state/settings';
import { titleWithKey } from '../keyboard/dispatcher';
import { openLink } from '../util/links';
import { promptDialog } from '../components/Dialog';

function Empty() {
  const host = () => S('ai.ollamaHost').replace(/^https?:\/\//, '');
  return (
    <Switch>
      <Match when={!S('ai.enabled')}>
        <EmptyState title="L'IA locale est désactivée." detail="La compilation, le PDF et le terminal fonctionnent normalement."
          actions={[{ label: "Activer l'IA locale", primary: true, run: () => void setSetting('ai.enabled', true) }]} />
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
  });
  const ready = () => S('ai.enabled') && ai.status?.state === 'online' && chatModels().length > 0;
  return (
    <section class="chat" classList={{ tab: !!props.asTab }} aria-label="Assistant" data-zone="assistant">
      <Show when={!props.asTab}>
        <div class="phead"><span class="ttl">Assistant</span><span class="grow" />
          <Show when={ready()}><ModelPicker /></Show>
          <button class="ibtn" title="Historique" onClick={(e) => void openHistoryMenu(e.currentTarget)}><Icon name="history" size={14} /></button>
          <button class="ibtn" title={titleWithKey('Nouvelle conversation', 'ai.newConversation')} onClick={() => newConversation()}><Icon name="plus" size={14} /></button>
        </div>
      </Show>
      <Show when={props.asTab}>
        <div class="chat-subhead">
          <Show when={ready()}><ModelPicker /></Show>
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
