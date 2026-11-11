// SPDX-License-Identifier: GPL-3.0-or-later
// Section Réglages « Base de connaissances » (Palier 2 tranche F) : statistiques,
// recherche FTS/hybride, ingestion d'un dossier avec sélecteur natif, enrichissement
// des embeddings. Pas d'UI de résultats avancée : extraits + méta, cliquables plus tard.
import { For, Show, createSignal, onMount } from 'solid-js';
import { Select } from '../components/controls';
import { Icon } from '../components/Icon';
import { kbEmbedPending, kbIngestFolder, kbSearch, kbStats } from '../ipc/commands';
import { isMock } from '../ipc/transport';
import { promptDialog } from '../components/Dialog';
import { notify } from '../state/notifications';
import type { IpcError, KbSearchHit, KbSearchMode, KbSourceKind, KbStatsInfo } from '../ipc/types';

const KIND_OPTIONS: { value: KbSourceKind; label: string }[] = [
  { value: 'cwl', label: '.cwl (Command Word Lists)' },
  { value: 'sty', label: '.sty utilisateur' },
  { value: 'packageDoc', label: 'Documentation de paquet' },
  { value: 'dependency', label: 'Fiches dépendances' },
];
const MODE_OPTIONS: { value: KbSearchMode; label: string }[] = [
  { value: 'fts', label: 'Plein texte (FTS5)' },
  { value: 'hybrid', label: 'Hybride (FTS5 + vectoriel si disponible)' },
];

async function pickFolder(): Promise<string | null> {
  if (isMock()) {
    return promptDialog(
      'Ingérer un dossier',
      'Backend simulé : saisissez un chemin (le sélecteur natif s\'ouvre dans l\'application réelle).',
      'C:\\texlive\\2026\\texmf-dist\\doc\\latex\\tikz\\cwl',
    );
  }
  const d = await import('@tauri-apps/plugin-dialog');
  const r = await d.open({ directory: true, multiple: false });
  return typeof r === 'string' ? r : null;
}

function fmtBytes(n: number): string {
  if (n < 1024) return `${n} o`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} Kio`;
  return `${(n / (1024 * 1024)).toFixed(1)} Mio`;
}

export function KnowledgeBaseSection() {
  const [stats, setStats] = createSignal<KbStatsInfo | null>(null);
  const [kind, setKind] = createSignal<KbSourceKind>('cwl');
  const [query, setQuery] = createSignal('');
  const [mode, setMode] = createSignal<KbSearchMode>('hybrid');
  const [hits, setHits] = createSignal<KbSearchHit[]>([]);
  const [busy, setBusy] = createSignal(false);

  const refresh = async (): Promise<void> => {
    try {
      setStats(await kbStats());
    } catch (e) {
      notify('error', (e as IpcError).message ?? 'Lecture des statistiques impossible.');
    }
  };

  onMount(() => { void refresh(); });

  const ingest = async (): Promise<void> => {
    const root = await pickFolder();
    if (!root) return;
    setBusy(true);
    try {
      const r = await kbIngestFolder({ root, sourceKind: kind() });
      notify('success', `Ingestion : ${r.added} ajouté(s), ${r.skippedSame} déjà présent(s), ${r.errors} erreur(s).`);
      await refresh();
    } catch (e) {
      notify('error', (e as IpcError).message ?? 'Ingestion impossible.');
    } finally {
      setBusy(false);
    }
  };

  const search = async (): Promise<void> => {
    const q = query().trim();
    if (!q) {
      setHits([]);
      return;
    }
    setBusy(true);
    try {
      const r = await kbSearch({ query: q, limit: 25, mode: mode() });
      setHits(r);
      if (r.length === 0) notify('info', `Aucun résultat pour « ${q} ».`);
    } catch (e) {
      notify('error', (e as IpcError).message ?? 'Recherche impossible.');
    } finally {
      setBusy(false);
    }
  };

  const enrich = async (): Promise<void> => {
    setBusy(true);
    try {
      const r = await kbEmbedPending({ batch: 50 });
      if (r.processed > 0) notify('success', `${r.processed} document(s) enrichi(s) d'un embedding.`);
      else notify('info', 'Aucun document à enrichir, ou Ollama (nomic-embed-text) n\'est pas disponible.');
      await refresh();
    } catch (e) {
      notify('error', (e as IpcError).message ?? 'Enrichissement impossible.');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div class="kb">
      <h4>Base de connaissances</h4>
      <p class="set-v1">Fichiers .cwl, styles .sty de l'utilisateur, documentation de paquets et fiches dépendances. Recherche plein texte toujours disponible ; recherche hybride (vecteurs) via Ollama + nomic-embed-text si installé localement.</p>

      <div class="kb-stats">
        <Show when={stats()} fallback={<span class="set-v1">Chargement…</span>}>
          {(s) => (
            <>
              <div class="kb-stat"><span class="kb-stat-n">{s().documents}</span><span class="kb-stat-l">documents</span></div>
              <div class="kb-stat"><span class="kb-stat-n">{fmtBytes(s().bytesTotal)}</span><span class="kb-stat-l">total</span></div>
              <For each={s().bySourceKind}>
                {(k) => <div class="kb-stat"><span class="kb-stat-n">{k.count}</span><span class="kb-stat-l mono">{k.kind}</span></div>}
              </For>
            </>
          )}
        </Show>
      </div>

      <div class="kb-actions">
        <div class="kb-row">
          <Select<KbSourceKind> value={kind()} options={KIND_OPTIONS} onChange={setKind} minWidth={240} />
          <button class="btn primary" disabled={busy()} onClick={() => void ingest()}>
            <Icon name="plus" size={13} /> Ingérer un dossier
          </button>
        </div>
        <div class="kb-row">
          <button class="btn" disabled={busy()} onClick={() => void enrich()}>
            Enrichir les embeddings (lot de 50)
          </button>
          <button class="lnk" onClick={() => void refresh()}>Rafraîchir</button>
        </div>
      </div>

      <div class="kb-search">
        <h5>Recherche</h5>
        <div class="kb-row">
          <input class="field-in" placeholder="Terme ou expression entre guillemets" value={query()}
            onInput={(e) => setQuery(e.currentTarget.value)}
            onKeyDown={(e) => { if (e.key === 'Enter') void search(); }} />
          <Select<KbSearchMode> value={mode()} options={MODE_OPTIONS} onChange={setMode} minWidth={260} />
          <button class="btn primary" disabled={busy() || !query().trim()} onClick={() => void search()}>Chercher</button>
        </div>
        <Show when={hits().length > 0}>
          <ol class="kb-hits">
            <For each={hits()}>
              {(h) => (
                <li class="kb-hit">
                  <div class="kb-hit-h">
                    <span class="kb-hit-t">{h.title ?? h.sourcePath}</span>
                    <span class="kb-hit-s mono">{h.sourceKind}</span>
                    <span class="kb-hit-score">{h.score.toFixed(3)}</span>
                  </div>
                  <div class="kb-hit-p mono">{h.sourcePath}</div>
                  <div class="kb-hit-snip">{h.snippet}</div>
                  <Show when={h.meta.length > 0}>
                    <div class="kb-hit-meta">
                      <For each={h.meta}>
                        {([k, v]) => <span class="kb-hit-chip mono">{k}:{v}</span>}
                      </For>
                    </div>
                  </Show>
                </li>
              )}
            </For>
          </ol>
        </Show>
      </div>
    </div>
  );
}
