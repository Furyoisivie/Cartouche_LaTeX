// SPDX-License-Identifier: GPL-3.0-or-later
// Sélecteur de fournisseur d'IA (Palier 1b) : à côté du ModelPicker. Choisit le fournisseur actif du
// chat (Ollama local ou distant). Marque visiblement un fournisseur distant (« distant »).
import { Show } from 'solid-js';
import type { MenuItem } from '../components/Menu';
import { openMenu } from '../components/Menu';
import { Icon } from '../components/Icon';
import { activeProvider, providers, selectProvider } from '../state/providers';

const KIND_LABEL = { ollama: 'Ollama local', openaiCompat: 'Compatible OpenAI', anthropic: 'Anthropic' } as const;

export function providerMenuItems(): MenuItem[] {
  const items: MenuItem[] = [];
  const cur = activeProvider();
  const locals = providers.list.filter((p) => !p.isRemote);
  const remotes = providers.list.filter((p) => p.isRemote);
  if (locals.length) {
    items.push({ header: true, label: 'Local' });
    for (const p of locals) items.push({ label: p.label, detail: KIND_LABEL[p.kind], checked: p.id === cur?.id, run: () => selectProvider(p.id) });
  }
  if (remotes.length) {
    items.push({ header: true, label: 'Distant' });
    for (const p of remotes) {
      items.push({
        label: p.label,
        detail: [KIND_LABEL[p.kind], p.enabled ? null : 'désactivé', p.hasKey ? null : 'sans clé'].filter(Boolean).join(', '),
        checked: p.id === cur?.id,
        run: () => selectProvider(p.id),
      });
    }
  }
  items.push({ separator: true });
  items.push({ label: 'Gérer les fournisseurs...', run: () => void openProviderSettings() });
  return items;
}

async function openProviderSettings(): Promise<void> {
  try {
    location.hash = 'providers';
  } catch {
    /* ignoré */
  }
  const { openSpecialTab, SETTINGS_TAB } = await import('../state/editors');
  openSpecialTab(SETTINGS_TAB);
}

export function ProviderPicker() {
  const cur = () => activeProvider();
  return (
    <button class="model prov-pick" classList={{ remote: !!cur()?.isRemote }} title="Fournisseur d'IA"
      onClick={(e) => openMenu(providerMenuItems(), e.currentTarget, { minWidth: 240 })}>
      <span class={`g ${cur()?.isRemote ? 'g-warn' : 'g-live'}`} />
      {cur()?.label ?? 'Fournisseur'}
      <Show when={cur()?.isRemote}><span class="prov-badge">distant</span></Show>
      <Icon name="chev" size={11} />
    </button>
  );
}
