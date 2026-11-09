// SPDX-License-Identifier: GPL-3.0-or-later
// Assistant Ollama (AI-04 à AI-16) : état Ollama, modèles, conversation courante, flux, annulation, historique.
import { batch } from 'solid-js';
import { createStore, produce } from 'solid-js/store';
import * as ipc from '../ipc/commands';
import { chatChannel } from '../ipc/channels';
import type {
  ChatMessage, ChatStats, ChatStreamEvent, ContextChip, ConversationMeta, IpcError, ModelInfo, OllamaStatus, PullProgressEvent,
} from '../ipc/types';
import { S } from './settings';
import { activeProvider, activeRemoteModel } from './providers';
import { mark } from '../util/perf';
import { buildMessages, contextBlock, fitHistory } from '../assistant/prompts';
import type { ContextPart } from '../assistant/context';

export interface Turn {
  id: string;
  role: 'user' | 'assistant';
  content: string;
  model: string | null;
  atMs: number;
  chips: ContextChip[];
  /** Contexte exact envoyé, pour l'aperçu des étiquettes */
  sentParts?: ContextPart[];
  stats: ChatStats | null;
  error: string | null;
  streaming: boolean;
  loadingModel: { model: string; sizeBytes: number | null } | null;
  /** Origine de la sélection (pour "Appliquer en diff") */
  target: { rel: string; fromLine: number; toLine: number; version: number; text: string } | null;
  /** Réponse structurée de "Corriger avec l'IA" */
  fix?: boolean;
  /** Contexte estimé en jetons au moment de l'envoi */
  ctxTokens?: number;
  /** Messages anciens non envoyés au modèle faute de place dans num_ctx (M-2) */
  droppedMessages?: number;
}

export interface AiOutputEntry { id: string; atMs: number; title: string; model: string; text: string; streaming: boolean; error: string | null; stats: ChatStats | null; }

interface AssistantState {
  status: OllamaStatus | null;
  models: ModelInfo[];
  modelsError: string | null;
  model: string | null;
  turns: Turn[];
  conversation: ConversationMeta | null;
  history: ConversationMeta[];
  requestId: string | null;
  pulls: Record<string, PullProgressEvent>;
  output: AiOutputEntry[];
  mounted: boolean;
  draft: string;
}
const [ai, setAi] = createStore<AssistantState>({
  status: null, models: [], modelsError: null, model: null, turns: [], conversation: null, history: [],
  requestId: null, pulls: {}, output: [], mounted: false, draft: '',
});
export { ai, setAi };

const uid = () => Math.random().toString(36).slice(2, 10) + Date.now().toString(36);

export const chatModels = () => ai.models.filter((m) => m.roles.includes('chat'));
export const isOnline = () => ai.status?.state === 'online';
export const isGenerating = () => !!ai.requestId;

export function currentModel(): string | null {
  const pref = ai.model ?? S('ai.chatModel');
  if (pref && ai.models.some((m) => m.name === pref)) return pref;
  return chatModels()[0]?.name ?? pref ?? null;
}

export function setStatus(s: OllamaStatus): void {
  const was = ai.status?.state;
  setAi('status', s);
  if (s.state === 'online' && was !== 'online') void refreshModels();
  if (s.state === 'online') {
    const loaded = new Set(s.loaded.map((l) => l.name));
    setAi('models', () => true, produce((m: ModelInfo) => { m.loaded = loaded.has(m.name); }));
  }
}
export async function refreshStatus(probe = true): Promise<void> {
  if (!S('ai.enabled')) return;
  try {
    setStatus(await ipc.ollamaStatus({ probe }));
  } catch {
    /* ignoré */
  }
}
export async function refreshModels(): Promise<void> {
  try {
    const list = await ipc.ollamaListModels();
    setAi({ models: list, modelsError: null });
  } catch (e) {
    setAi('modelsError', (e as IpcError).message);
  }
}
export function selectModel(name: string): void {
  setAi('model', name);
}

export async function startServer(): Promise<void> {
  try {
    setStatus(await ipc.ollamaStartServer());
  } catch (e) {
    const { notify } = await import('./notifications');
    notify('error', (e as IpcError).message);
  }
}

// ------------------------------------------------------------------ envoi et flux
export interface SendOptions {
  text: string;
  parts: ContextPart[];
  chips: ContextChip[];
  target: Turn['target'];
  format?: unknown;
  ctxTokens: number;
  /** Vers "Sortie IA" au lieu de la transcription */
  toOutput?: { title: string };
  fix?: boolean;
}

const MSG_CONTEXT = (n: number) =>
  `La génération s'est arrêtée : contexte dépassé (${n.toLocaleString('fr-FR')} jetons). Retirez des éléments de contexte ou augmentez num_ctx.`;

function errorText(err: IpcError): string {
  if (err.code === 'cancelled') return 'Génération arrêtée.';
  if (err.code === 'ollamaOffline') return err.message || `Ollama ne répond pas sur ${S('ai.ollamaHost').replace(/^https?:\/\//, '')}.`;
  if (err.code === 'modelNotFound') return err.message || 'Modèle introuvable.';
  if (/context/i.test(err.message)) return MSG_CONTEXT(S('ai.numCtx'));
  if (err.code === 'network') return `Connexion à Ollama interrompue : ${err.message}`;
  return err.message;
}

export async function send(o: SendOptions): Promise<{ text: string; ok: boolean }> {
  // Palier 1b : le fournisseur actif décide du modèle et du routage (local Ollama ou distant).
  const prov = activeProvider();
  const remote = !!prov?.isRemote;
  const model = remote ? activeRemoteModel() : currentModel();
  if (!model) return { text: '', ok: false };
  if (ai.requestId) await stop();
  const history: ChatMessage[] = ai.turns
    .filter((t) => !t.error && t.content && !t.fix)
    .map((t) => ({ role: t.role, content: t.content }));
  // Les échanges les plus anciens sont retirés pour tenir dans num_ctx (M-2).
  const fit = fitHistory(o.toOutput ? [] : history, o.text + contextBlock(o.parts), S('ai.numCtx'));
  const messages = buildMessages(fit.history, o.text, o.parts);
  const userTurn: Turn = {
    id: uid(), role: 'user', content: o.text, model: null, atMs: Date.now(), chips: o.chips, sentParts: o.parts,
    stats: null, error: null, streaming: false, loadingModel: null, target: o.target, fix: o.fix, ctxTokens: o.ctxTokens,
    droppedMessages: fit.dropped || undefined,
  };
  const aiTurn: Turn = {
    id: uid(), role: 'assistant', content: '', model, atMs: Date.now(), chips: [], stats: null, error: null,
    streaming: true, loadingModel: null, target: o.target, fix: o.fix, ctxTokens: o.ctxTokens,
  };
  let outId: string | null = null;
  if (o.toOutput) {
    outId = uid();
    setAi('output', (x) => [{ id: outId!, atMs: Date.now(), title: o.toOutput!.title, model, text: '', streaming: true, error: null, stats: null }, ...x].slice(0, 50));
  } else setAi('turns', (t) => [...t, userTurn, aiTurn]);

  const update = (fn: (t: Turn) => void) => {
    if (outId) {
      setAi('output', (x) => x.id === outId, produce((e: AiOutputEntry) => {
        const tmp = { ...aiTurn, content: e.text, stats: e.stats, error: e.error, streaming: e.streaming } as Turn;
        fn(tmp);
        e.text = tmp.content; e.stats = tmp.stats; e.error = tmp.error; e.streaming = tmp.streaming;
      }));
    } else setAi('turns', (t) => t.id === aiTurn.id, produce(fn));
  };

  let full = '';
  let pending = '';
  let raf = 0;
  const flush = () => {
    raf = 0;
    if (!pending) return;
    const chunk = pending;
    pending = '';
    update((t) => { t.content += chunk; t.loadingModel = null; });
  };
  const sentAt = performance.now();
  let first = true;
  return new Promise((resolve) => {
    const finish = (ok: boolean) => {
      if (raf) cancelAnimationFrame(raf);
      flush();
      batch(() => {
        update((t) => { t.streaming = false; t.loadingModel = null; });
        setAi('requestId', null);
      });
      if (!o.toOutput) void persistTurns([userTurn, { ...aiTurn, content: full }]);
      resolve({ text: full, ok });
    };
    void (async () => {
      const ch = await chatChannel((ev: ChatStreamEvent) => {
        switch (ev.type) {
          case 'loading':
            update((t) => { t.loadingModel = { model: ev.model, sizeBytes: ev.sizeBytes }; });
            break;
          case 'delta':
            if (first) { first = false; mark('aiFirstToken'); void (performance.now() - sentAt); }
            full += ev.content;
            pending += ev.content;
            if (!raf) raf = requestAnimationFrame(flush);
            break;
          case 'done':
            update((t) => {
              t.stats = ev.stats;
              if (ev.doneReason === 'length' && !full) t.error = MSG_CONTEXT(S('ai.numCtx'));
            });
            finish(!(ev.doneReason === 'length' && !full));
            break;
          case 'error':
            update((t) => { t.error = errorText(ev.error); });
            finish(false);
            break;
        }
      });
      try {
        const { requestId } = await ipc.aiChatStart(
          {
            model, messages,
            options: { numCtx: S('ai.numCtx'), temperature: S('ai.temperature') },
            keepAlive: S('ai.keepAlive'), format: o.format ?? null, think: false,
            providerId: prov?.id ?? null,
          },
          ch,
        );
        setAi('requestId', requestId);
        mark('aiRequestSent');
      } catch (e) {
        update((t) => { t.error = errorText(e as IpcError); });
        finish(false);
      }
    })();
  });
}

export async function stop(): Promise<void> {
  const id = ai.requestId;
  if (!id) return;
  try {
    await ipc.aiChatCancel({ requestId: id });
  } catch {
    /* déjà terminé */
  }
}

// ------------------------------------------------------------------ historique (AI-15)
async function persistTurns(turns: Turn[]): Promise<void> {
  try {
    let conv = ai.conversation;
    if (!conv) {
      const first = turns.find((t) => t.role === 'user')?.content ?? 'Conversation';
      const title = first.split(/\s+/).slice(0, 8).join(' ');
      conv = await ipc.chatCreate({ title, model: currentModel() });
      setAi('conversation', conv);
    }
    const meta = await ipc.chatAppend({
      id: conv.id,
      turns: turns.map((t) => ({ id: t.id, role: t.role, content: t.content, model: t.model, atMs: t.atMs, chips: t.chips, stats: t.stats, error: t.error })),
    });
    setAi('conversation', meta);
  } catch {
    /* l'historique n'est pas critique */
  }
}
export async function loadHistory(): Promise<void> {
  try {
    setAi('history', await ipc.chatList());
  } catch {
    /* ignoré */
  }
}
export async function openConversation(id: string): Promise<void> {
  const c = await ipc.chatLoad({ id });
  setAi({
    conversation: c.meta,
    turns: c.turns.filter((t) => t.role !== 'system').map((t) => ({
      id: t.id, role: t.role as 'user' | 'assistant', content: t.content, model: t.model, atMs: t.atMs, chips: t.chips,
      stats: t.stats, error: t.error, streaming: false, loadingModel: null, target: null,
    })),
  });
}
export function newConversation(): void {
  void stop();
  setAi({ conversation: null, turns: [] });
}
export async function regenerate(turnId: string): Promise<void> {
  const i = ai.turns.findIndex((t) => t.id === turnId);
  if (i < 1) return;
  const user = ai.turns[i - 1];
  setAi('turns', (t) => t.slice(0, i - 1));
  await send({ text: user.content, parts: user.sentParts ?? [], chips: user.chips, target: user.target, ctxTokens: user.ctxTokens ?? 0 });
}

// ------------------------------------------------------------------ téléchargement de modèles
export async function pull(model: string): Promise<void> {
  try {
    const { pullId } = await ipc.ollamaPull({ model });
    setAi('pulls', pullId, { pullId, model, status: 'pulling', completedBytes: 0, totalBytes: null });
  } catch (e) {
    const { notify } = await import('./notifications');
    notify('error', (e as IpcError).message);
  }
}
export async function cancelPull(pullId: string): Promise<void> {
  await ipc.ollamaPullCancel({ pullId }).catch(() => undefined);
}
export function onPullProgress(p: PullProgressEvent): void {
  setAi('pulls', p.pullId, p);
}
export function onPullDone(pullId: string): void {
  setAi('pulls', produce((p) => { delete p[pullId]; }));
  void refreshModels();
}
