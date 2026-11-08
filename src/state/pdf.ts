// SPDX-License-Identifier: GPL-3.0-or-later
// État du volet PDF (PDF-*, SYN-08) : document courant, page, zoom, ajustement, repère SyncTeX.
import { createStore } from 'solid-js/store';
import type { PdfDocumentRef, PdfRect } from '../ipc/types';

export type FitMode = 'actual' | 'pageWidth' | 'textWidth' | 'page' | 'custom';

export interface PdfState {
  doc: PdfDocumentRef | null;
  pageCount: number;
  page: number;
  zoom: number;
  fit: FitMode;
  loading: boolean;
  error: string | null;
  /** Rectangles du repère SyncTeX avant, buildId et horodatage (pour relancer l'animation) */
  marker: { rects: PdfRect[]; atMs: number; label: string } | null;
  /** Position copiée par Ctrl+Shift+clic (repères sur les règles) */
  pointer: { page: number; xPt: number; yPt: number } | null;
  findOpen: boolean;
  findQuery: string;
  findHits: number;
  findIndex: number;
  /** Requête SyncTeX inverse en attente du nouveau document (SYN-11) */
}

const [pdf, setPdf] = createStore<PdfState>({
  doc: null, pageCount: 0, page: 1, zoom: 1, fit: 'textWidth', loading: false, error: null, marker: null,
  pointer: null, findOpen: false, findQuery: '', findHits: 0, findIndex: 0,
});
export { pdf, setPdf };

export const ZOOM_STEPS = [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4];
export function nextZoom(z: number, dir: 1 | -1): number {
  if (dir > 0) return ZOOM_STEPS.find((s) => s > z + 0.001) ?? 4;
  for (let i = ZOOM_STEPS.length - 1; i >= 0; i--) if (ZOOM_STEPS[i] < z - 0.001) return ZOOM_STEPS[i];
  return 0.25;
}

export const FIT_LABEL: Record<FitMode, string> = {
  actual: 'Taille réelle', pageWidth: 'Largeur de page', textWidth: 'Largeur du texte', page: 'Page entière', custom: '',
};

/** API impérative du visualiseur, installée par PdfPane quand il est monté. */
export interface PdfController {
  showRects(rects: PdfRect[], label: string, opts?: { silent?: boolean }): void;
  gotoPage(n: number): void;
  setZoom(z: number): void;
  setFit(f: FitMode): void;
  focus(): void;
  find(q: string, dir?: 1 | -1): void;
}
let controller: PdfController | null = null;
export function setPdfController(c: PdfController | null): void {
  controller = c;
}
export const pdfController = () => controller;
