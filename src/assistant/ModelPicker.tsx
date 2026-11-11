// SPDX-License-Identifier: GPL-3.0-or-later
// Sélecteur de modèle (AI-04) : groupé par rôle, taille, quantification, état chargé ; "Télécharger un modèle".
// Palier 1b : la liste provient du fournisseur actif (Ollama local, ou provider_models pour un distant).
import type { MenuItem } from '../components/Menu';
import { openMenu } from '../components/Menu';
import { Icon } from '../components/Icon';
import { ai, cancelPull, currentModel, pull, selectModel } from '../state/assistant';
import {
  activeProvider, activeRemoteModel, activeRemoteModels, fetchProviderModels, isRemoteActive, providers, selectRemoteModel,
} from '../state/providers';
import { promptDialog } from '../components/Dialog';
import { fmtBytes } from '../util/text';
import type { ModelRole } from '../ipc/types';

const ROLE_LABEL: Record<ModelRole, string> = { chat: 'Chat', fim: 'FIM (v1)', embedding: 'Embeddings (v1)', vision: 'Vision (v2)' };

/** Menu des modèles d'un fournisseur distant. */
function remoteMenuItems(): MenuItem[] {
  const p = activeProvider();
  if (!p) return [];
  const items: MenuItem[] = [];
  const list = activeRemoteModels();
  if (list.length) {
    items.push({ header: true, label: 'Chat' });
    for (const m of list) {
      items.push({
        label: m.name,
        detail: [m.parameterSize && m.parameterSize !== '—' ? m.parameterSize : null, m.contextLength ? `${Math.round(m.contextLength / 1000)}k ctx` : null].filter(Boolean).join(', '),
        checked: m.name === activeRemoteModel(),
        run: () => selectRemoteModel(p.id, m.name),
      });
    }
  } else {
    items.push({ header: true, label: providers.modelsError[p.id] ? 'Erreur' : 'Aucun modèle' });
  }
  items.push({ separator: true });
  items.push({ label: providers.modelsLoading[p.id] ? 'Actualisation...' : 'Actualiser la liste', disabled: providers.modelsLoading[p.id] || undefined, run: () => void fetchProviderModels(p.id) });
  return items;
}

export function modelMenuItems(): MenuItem[] {
  if (isRemoteActive()) return remoteMenuItems();
  const items: MenuItem[] = [];
  for (const role of ['chat', 'fim', 'embedding', 'vision'] as ModelRole[]) {
    const ms = ai.models.filter((m) => m.roles.includes(role));
    if (!ms.length) continue;
    items.push({ header: true, label: ROLE_LABEL[role] });
    for (const m of ms) {
      items.push({
        label: m.name,
        detail: [fmtBytes(m.sizeBytes), m.quantization, m.loaded ? 'chargé' : null].filter(Boolean).join(', '),
        checked: m.name === currentModel(),
        disabled: role === 'chat' ? false : 'Rôle réservé v1',
        run: () => selectModel(m.name),
      });
    }
  }
  for (const p of Object.values(ai.pulls)) {
    const pct = p.totalBytes ? Math.round(((p.completedBytes ?? 0) / p.totalBytes) * 100) : 0;
    items.push({ separator: true }, { label: `${p.model} : ${pct} %${p.totalBytes ? `, ${fmtBytes(p.completedBytes ?? 0)} sur ${fmtBytes(p.totalBytes)}` : ''}`, detail: 'Annuler', run: () => void cancelPull(p.pullId) });
  }
  items.push({ separator: true });
  items.push({
    label: 'Télécharger un modèle...',
    run: async () => {
      const name = await promptDialog('Télécharger un modèle', 'Nom du modèle Ollama (suggestions : qwen3.5:4b, 2,6 Go ; qwen3.5:9b, 5,4 Go) :', 'qwen3.5:4b');
      if (name) void pull(name.trim());
    },
  });
  return items;
}

export function ModelPicker() {
  const remote = () => isRemoteActive();
  const name = () => (remote() ? activeRemoteModel() : currentModel());
  const loaded = () => (remote() ? true : ai.models.find((m) => m.name === currentModel())?.loaded);
  return (
    <button class="model" title={remote() ? 'Modèle (fournisseur distant)' : 'Modèle (Ollama)'} onClick={(e) => openMenu(modelMenuItems(), e.currentTarget, { minWidth: 300 })}>
      <span class={`g ${loaded() ? 'g-live' : 'g-idle'}`} />
      {name() ?? 'Aucun modèle'}
      <Icon name="chev" size={11} />
    </button>
  );
}
