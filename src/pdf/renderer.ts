// SPDX-License-Identifier: GPL-3.0-or-later
// Interface de rendu PDF (3.7) : implémentation unique PdfJsRenderer au MVP, rendu pdfium côté Rust en v2.

export interface PageSize { width: number; height: number; rotation: number; }
export interface TextItem { str: string; x: number; y: number; width: number; height: number; }
export interface PdfLinkTarget { kind: 'internal'; page: number; y: number | null; }
export interface PdfLink { rect: [number, number, number, number]; target: PdfLinkTarget | { kind: 'external'; url: string }; }

export interface PdfRenderer {
  load(url: string): Promise<void>;
  readonly pageCount: number;
  /** Taille en points PDF (rotation appliquée) */
  pageSize(n: number): PageSize;
  render(n: number, scale: number, canvas: HTMLCanvasElement, signal?: AbortSignal): Promise<void>;
  /** Éléments de texte en points PDF, origine en haut à gauche (couche texte à la demande) */
  textLayer(n: number): Promise<TextItem[]>;
  links(n: number): Promise<PdfLink[]>;
  destroy(): void;
}
