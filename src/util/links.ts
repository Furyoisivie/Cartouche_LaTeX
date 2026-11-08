// SPDX-License-Identifier: GPL-3.0-or-later
// Ouverture d'URL externes après confirmation (PDF-09, TRM-06, R17).
import { confirmDialog } from '../components/Dialog';
import { isMock } from '../ipc/transport';

export async function openLink(url: string): Promise<void> {
  if (!/^https?:\/\//i.test(url)) return;
  if (!(await confirmDialog('Ouvrir le lien', `Ouvrir ${url} dans le navigateur ?`, 'Ouvrir'))) return;
  if (isMock()) window.open(url, '_blank', 'noopener');
  else (await import('@tauri-apps/plugin-opener')).openUrl(url);
}
