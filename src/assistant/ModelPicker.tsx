// SPDX-License-Identifier: GPL-3.0-or-later
// Sélecteur de modèle (AI-04) : groupé par rôle, taille, quantification, état chargé ; "Télécharger un modèle".
import type { MenuItem } from '../components/Menu';
import { openMenu } from '../components/Menu';
import { Icon } from '../components/Icon';
import { ai, cancelPull, currentModel, pull, selectModel } from '../state/assistant';
import { promptDialog } from '../components/Dialog';
import { fmtBytes } from '../util/text';
import type { ModelRole } from '../ipc/types';

const ROLE_LABEL: Record<ModelRole, string> = { chat: 'Chat', fim: 'FIM (v1)', embedding: 'Embeddings (v1)', vision: 'Vision (v2)' };

export function modelMenuItems(): MenuItem[] {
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
  items.push({ label: 'Fournisseur compatible OpenAI... (v1)', disabled: 'Disponible en v1' });
  return items;
}

export function ModelPicker() {
  const loaded = () => ai.models.find((m) => m.name === currentModel())?.loaded;
  return (
    <button class="model" title="Modèle (Ollama)" onClick={(e) => openMenu(modelMenuItems(), e.currentTarget, { minWidth: 300 })}>
      <span class={`g ${loaded() ? 'g-live' : 'g-idle'}`} />
      {currentModel() ?? 'Aucun modèle'}
      <Icon name="chev" size={11} />
    </button>
  );
}
