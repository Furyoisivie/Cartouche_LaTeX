// SPDX-License-Identifier: GPL-3.0-or-later
// Commandes de la visionneuse (portée `pdf`, PDF-04).
import { registerCommands } from '../palette/commandRegistry';
import { pdf, pdfController, setPdf, nextZoom } from '../state/pdf';
import { promptDialog } from '../components/Dialog';
import { setLayout, layout } from '../state/layout';
import { isMock } from '../ipc/transport';
import { notify } from '../state/notifications';
import * as ipc from '../ipc/commands';
import type { IpcError } from '../ipc/types';

const c = () => pdfController();
const noPdf = () => (pdf.doc ? null : 'Aucun PDF');

export async function openExternalPdf(): Promise<void> {
  if (!pdf.doc) return;
  if (isMock()) return void notify('info', `Backend simulé : ouverture de ${pdf.doc.pdfAbs} dans la visionneuse externe.`);
  await ipc.pdfOpenExternal().catch((e: IpcError) => notify('error', e.message));
}
export async function copyPdfPath(): Promise<void> {
  if (pdf.doc) await navigator.clipboard?.writeText(pdf.doc.pdfAbs).catch(() => undefined);
}

export function registerPdfCommands(): void {
  registerCommands([
    { id: 'pdf.firstPage', title: 'Première page', category: 'PDF', run: () => c()?.gotoPage(1), disabled: noPdf },
    { id: 'pdf.lastPage', title: 'Dernière page', category: 'PDF', run: () => c()?.gotoPage(pdf.pageCount), disabled: noPdf },
    { id: 'pdf.nextPage', title: 'Page suivante', category: 'PDF', run: () => c()?.gotoPage(Math.min(pdf.pageCount, pdf.page + 1)), disabled: noPdf },
    { id: 'pdf.prevPage', title: 'Page précédente', category: 'PDF', run: () => c()?.gotoPage(Math.max(1, pdf.page - 1)), disabled: noPdf },
    {
      id: 'pdf.gotoPage', title: 'Aller à la page', category: 'PDF', disabled: noPdf,
      run: async () => {
        const v = await promptDialog('Aller à la page', `Page (1 à ${pdf.pageCount}) :`, String(pdf.page));
        const n = Number(v);
        if (n >= 1) c()?.gotoPage(Math.min(n, pdf.pageCount));
      },
    },
    { id: 'pdf.zoomIn', title: 'Zoom avant', category: 'PDF', run: () => c()?.setZoom(nextZoom(pdf.zoom, 1)), disabled: noPdf },
    { id: 'pdf.zoomOut', title: 'Zoom arrière', category: 'PDF', run: () => c()?.setZoom(nextZoom(pdf.zoom, -1)), disabled: noPdf },
    { id: 'pdf.fitActual', title: 'Taille réelle', category: 'PDF', run: () => c()?.setFit('actual'), disabled: noPdf },
    { id: 'pdf.fitWidth', title: 'Largeur de page', category: 'PDF', run: () => c()?.setFit('pageWidth'), disabled: noPdf },
    { id: 'pdf.fitText', title: 'Largeur du texte', category: 'PDF', run: () => c()?.setFit('textWidth'), disabled: noPdf },
    { id: 'pdf.fitPage', title: 'Page entière', category: 'PDF', run: () => c()?.setFit('page'), disabled: noPdf },
    { id: 'pdf.fullscreen', title: 'Plein écran du PDF', category: 'PDF', run: () => setLayout('pdfFullscreen', !layout.pdfFullscreen), disabled: noPdf },
    { id: 'pdf.find', title: 'Rechercher dans le PDF', category: 'PDF', run: () => { setPdf('findOpen', true); requestAnimationFrame(() => document.querySelector<HTMLInputElement>('#pdf-find')?.focus()); }, disabled: noPdf },
    { id: 'pdf.openExternal', title: 'Ouvrir le PDF dans la visionneuse externe', category: 'PDF', run: () => void openExternalPdf(), disabled: noPdf },
    { id: 'pdf.copyPath', title: 'Copier le chemin du PDF', category: 'PDF', run: () => void copyPdfPath(), disabled: noPdf },
  ]);
}
