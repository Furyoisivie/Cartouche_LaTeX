// SPDX-License-Identifier: GPL-3.0-or-later
// Zone de saisie (UX 6.7) : étiquettes actives (Fichier courant, Sélection, Erreurs, Base de connaissances,
// "+"), champ 3 à 10 lignes, mentions @ avec complétion, budget de contexte, Envoyer / Arrêter.
import { For, Show, createEffect, createMemo, createSignal, on } from 'solid-js';
import { createStore } from 'solid-js/store';
import { Icon } from '../components/Icon';
import { openMenu } from '../components/Menu';
import { ChipView } from './ContextChips';
import { buildContext, buildKbPart, parseMentions, type ChipToggles } from './context';
import { contextInput, currentSelection } from '../commands/ai';
import { ai, currentModel, isGenerating, send, setAi, stop } from '../state/assistant';
import { activeProvider, activeRemoteModel, grantEgressConsent, hasEgressConsent, isRemoteActive } from '../state/providers';
import { confirmDialog } from '../components/Dialog';
import { S } from '../state/settings';
import { notify } from '../state/notifications';
import { problems } from '../state/diagnostics';
import { activeRel, bufferText, cursor } from '../state/editors';
import { fileList } from '../state/files';
import { fmtK } from '../util/text';
import * as ipc from '../ipc/commands';

/** Nombre de résultats KB récupérés par envoi (J1 : constante, pourra devenir un setting). */
const KB_TOPK = 5;
/** Longueur minimale de la question avant de lancer une recherche KB. */
const KB_MIN_QUERY_CHARS = 3;

const [toggles, setToggles] = createStore<ChipToggles & { selAuto: boolean; errAuto: boolean }>({
  file: true, selection: false, errors: false, preamble: false, kb: false, selAuto: true, errAuto: true,
});
const [extra, setExtra] = createSignal<{ rel: string; text: string }[]>([]);

export function Composer() {
  let ta!: HTMLTextAreaElement;
  const [mention, setMention] = createSignal<{ q: string; at: number } | null>(null);
  // Modèle actif : distant (fournisseur) ou local (Ollama).
  const activeModel = () => (isRemoteActive() ? activeRemoteModel() : currentModel());
  const hasSel = () => !!currentSelection();
  const hasErrors = () => problems.list.some((d) => d.severity === 'error');
  // Activation automatique (AI-08) : sélection présente, dernière compilation en erreur
  createEffect(on(() => [hasSel(), cursor().selChars], () => { if (toggles.selAuto) setToggles('selection', hasSel()); }));
  createEffect(on(hasErrors, (e) => { if (toggles.errAuto) setToggles('errors', e); }));

  const ctx = createMemo(() => {
    void cursor().line;
    void activeRel();
    const m = parseMentions(ai.draft, fileList().map((f) => f.rel));
    const t: ChipToggles = {
      file: toggles.file, selection: toggles.selection || m.selection, errors: toggles.errors || m.errors, preamble: toggles.preamble || m.preamble,
      kb: toggles.kb,
    };
    const files = [...extra(), ...m.files.filter((f) => !extra().some((x) => x.rel === f)).map((rel) => ({ rel, text: bufferText(rel) ?? '' }))];
    return buildContext(contextInput(files), t, S('ai.numCtx'), ai.draft.length);
  });
  const pct = () => Math.min(1, ctx().tokens / S('ai.numCtx'));
  const fileChip = () => ctx().parts.find((p) => p.chip.kind === 'file');

  const submit = async () => {
    const text = ai.draft.trim();
    if (!text || !activeModel()) return;
    // Garde-fou d'envoi distant : avertissement une seule fois par fournisseur (AI, Palier 1b).
    const prov = activeProvider();
    if (prov?.isRemote && !hasEgressConsent(prov.id)) {
      const ok = await confirmDialog(
        'Envoi vers un fournisseur distant',
        `Le contexte sélectionné (fichier, sélection, erreurs, préambule) sera envoyé à « ${prov.label} » (${prov.baseUrl}). Un fournisseur distant n'est pas local : ces données quittent votre poste.`,
        'Envoyer',
      );
      if (!ok) return;
      grantEgressConsent(prov.id);
    }
    const c = ctx();
    const sel = currentSelection();
    const v = activeRel();
    setAi('draft', '');
    setExtra([]);
    ta.style.height = '';
    // Base de connaissances (J1) : si le chip KB est actif et la question est assez
    // longue, on cherche des hits et on les ajoute en tête du contexte. Mode 'hybrid' :
    // le backend dégrade naturellement en FTS5 si les embeddings sont absents (Ollama
    // hors ligne ou pas de nomic-embed-text). Un échec IPC n'empêche pas l'envoi.
    const parts = [...c.parts];
    let tokens = c.tokens;
    if (toggles.kb && text.length >= KB_MIN_QUERY_CHARS) {
      try {
        const hits = await ipc.kbSearch({ query: text, limit: KB_TOPK, mode: 'hybrid' });
        const kbPart = buildKbPart(hits);
        if (kbPart) {
          parts.unshift(kbPart);
          tokens += Math.ceil(kbPart.text.length / 3.5);
        }
      } catch {
        notify('warning', 'Base de connaissances indisponible, envoi sans contexte KB.');
      }
    }
    await send({
      text, parts, chips: parts.map((p) => p.chip), ctxTokens: tokens,
      target: sel ? { rel: sel.rel, fromLine: sel.fromLine, toLine: sel.toLine, version: 0, text: sel.text } : null,
    });
    void v;
  };
  const onKey = (e: KeyboardEvent) => {
    if (mention() && (e.key === 'Enter' || e.key === 'Tab')) {
      const first = mentionItems()[0];
      if (first) { e.preventDefault(); applyMention(first); return; }
    }
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      if (!isGenerating()) void submit();
      return;
    }
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (isGenerating()) void stop();
      else if (mention()) setMention(null);
      else import('../commands/view').then((m) => m.focusEditor());
    }
  };
  const autosize = () => {
    ta.style.height = 'auto';
    ta.style.height = `${Math.min(10 * 19 + 14, Math.max(3 * 19 + 14, ta.scrollHeight + 2))}px`;
  };
  const onInput = () => {
    setAi('draft', ta.value);
    autosize();
    const before = ta.value.slice(0, ta.selectionStart);
    const m = before.match(/@([\p{L}\w./-]*)$/u);
    setMention(m ? { q: m[1].toLowerCase(), at: before.length - m[0].length } : null);
  };
  const mentionItems = createMemo(() => {
    const m = mention();
    if (!m) return [] as string[];
    const base = ['sélection', 'erreurs', 'préambule'];
    const fl = fileList().filter((f) => /\.(tex|sty|bib|cls)$/.test(f.rel)).map((f) => f.rel);
    return [...base, ...fl].filter((x) => x.toLowerCase().includes(m.q)).slice(0, 8);
  });
  const applyMention = (x: string) => {
    const m = mention();
    if (!m) return;
    const v = ta.value;
    const end = ta.selectionStart;
    ta.value = v.slice(0, m.at) + '@' + x + ' ' + v.slice(end);
    setAi('draft', ta.value);
    setMention(null);
    ta.focus();
  };
  const addFile = (e: MouseEvent) => {
    const files = fileList().filter((f) => /\.(tex|sty|bib|cls)$/.test(f.rel));
    openMenu(files.map((f) => ({
      label: f.rel, checked: extra().some((x) => x.rel === f.rel),
      run: async () => {
        if (extra().some((x) => x.rel === f.rel)) return setExtra((l) => l.filter((x) => x.rel !== f.rel));
        const text = bufferText(f.rel) ?? (await ipc.fsReadFile({ rel: f.rel }).then((r) => r.text).catch(() => ''));
        setExtra((l) => [...l, { rel: f.rel, text }]);
      },
    })), e.currentTarget as HTMLElement, { minWidth: 280 });
  };
  return (
    <div class="composer">
      <Show when={isRemoteActive()}>
        <div class="egress" role="note" title="Les requêtes et le contexte partent vers un serveur distant">
          <Icon name="alert" size={12} />
          <span>Envoi distant vers <b>{activeProvider()?.label}</b> <span class="egress-host">{activeProvider()?.baseUrl.replace(/^https?:\/\//, '')}</span></span>
        </div>
      </Show>
      <div class="chips">
        <ChipView chip={{ kind: 'file', label: 'Fichier courant', rel: null, fromLine: null, toLine: null, chars: 0 }} on={toggles.file} off={!toggles.file}
          note={fileChip()?.truncatedNote ?? null} preview={fileChip()?.text} onToggle={() => setToggles('file', !toggles.file)} />
        <ChipView chip={{ kind: 'selection', label: currentSelection() ? `Sélection l.${currentSelection()!.fromLine} à ${currentSelection()!.toLine}` : 'Sélection', rel: null, fromLine: null, toLine: null, chars: 0 }}
          on={toggles.selection && hasSel()} off={!(toggles.selection && hasSel())} disabled={hasSel() ? undefined : 'Aucune sélection dans l\'éditeur'}
          onToggle={() => setToggles({ selection: !toggles.selection, selAuto: false })} />
        <ChipView chip={{ kind: 'errors', label: hasErrors() ? `Erreurs (${problems.list.filter((d) => d.severity === 'error').length})` : 'Erreurs', rel: null, fromLine: null, toLine: null, chars: 0 }}
          on={toggles.errors && hasErrors()} off={!(toggles.errors && hasErrors())} disabled={hasErrors() ? undefined : 'La dernière compilation n\'a pas d\'erreur'}
          onToggle={() => setToggles({ errors: !toggles.errors, errAuto: false })} />
        <ChipView chip={{ kind: 'preamble', label: 'Préambule', rel: null, fromLine: null, toLine: null, chars: 0 }} on={toggles.preamble} off={!toggles.preamble} onToggle={() => setToggles('preamble', !toggles.preamble)} />
        <For each={extra()}>
          {(f) => <ChipView chip={{ kind: 'extraFile', label: f.rel.split('/').pop()!, rel: f.rel, fromLine: null, toLine: null, chars: f.text.length }} on onToggle={() => setExtra((l) => l.filter((x) => x.rel !== f.rel))} />}
        </For>
        <ChipView chip={{ kind: 'kb', label: 'Base de connaissances', rel: null, fromLine: null, toLine: null, chars: 0 }}
          on={toggles.kb} off={!toggles.kb} onToggle={() => setToggles('kb', !toggles.kb)} />
        <button class="chip add" title="Ajouter un fichier au contexte" onClick={addFile}><Icon name="plus" size={12} /></button>
      </div>
      <div class="input-wrap">
        <textarea
          id="chat-input"
          ref={ta}
          class="input"
          rows={3}
          placeholder={`Demander à ${activeModel() ?? (isRemoteActive() ? activeProvider()?.label ?? 'un fournisseur' : 'Ollama')}, @ pour ajouter du contexte`}
          value={ai.draft}
          onInput={onInput}
          onKeyDown={onKey}
          data-scope="chat"
          aria-label="Message pour l'assistant"
        />
        <Show when={mention() && mentionItems().length}>
          <div class="mention-pop" role="listbox">
            <For each={mentionItems()}>{(x) => <button class="menu-item" onMouseDown={(e) => { e.preventDefault(); applyMention(x); }}>@{x}</button>}</For>
          </div>
        </Show>
      </div>
      <div class="foot">
        <span class="ctx num" classList={{ warn: pct() > 0.8 }} title={`Contexte estimé : ${fmtK(ctx().tokens)} jetons sur num_ctx ${fmtK(S('ai.numCtx'))}`}>
          {fmtK(ctx().tokens)} / {fmtK(S('ai.numCtx'))}<i style={{ '--p': `${Math.round(pct() * 100)}%` }} />
        </span>
        <span class="grow" />
        <Show when={isGenerating()} fallback={
          <>
            <kbd>Entrée</kbd>
            <button class="btn primary" disabled={!ai.draft.trim() || !activeModel()} onClick={() => void submit()}><Icon name="send" size={13} />Envoyer</button>
          </>
        }>
          <kbd>Échap</kbd>
          <button class="btn" onClick={() => void stop()}><span class="stop-sq" />Arrêter</button>
        </Show>
      </div>
    </div>
  );
}
