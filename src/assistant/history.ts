// SPDX-License-Identifier: GPL-3.0-or-later
// Menu Historique (AI-15).
import { openMenu } from '../components/Menu';
import { ai, loadHistory, newConversation, openConversation } from '../state/assistant';
import { fmtRelative } from '../util/text';

export async function openHistoryMenu(anchor: HTMLElement): Promise<void> {
  await loadHistory();
  openMenu([
    { label: 'Nouvelle conversation', hint: 'Ctrl+Alt+N', run: () => newConversation() },
    { separator: true },
    ...(ai.history.length
      ? ai.history.map((c) => ({ label: c.title, detail: `${fmtRelative(c.updatedAtMs)}, ${c.turnCount} tours`, checked: c.id === ai.conversation?.id, run: () => void openConversation(c.id) }))
      : [{ label: 'Aucune conversation enregistrée', disabled: true }]),
  ], anchor, { minWidth: 300 });
}
