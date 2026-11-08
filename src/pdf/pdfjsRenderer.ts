// SPDX-License-Identifier: GPL-3.0-or-later
// PdfRenderer fondé sur pdfjs-dist (Apache-2.0), worker empaqueté localement (jamais depuis un CDN).
// Chargé dynamiquement au premier PDF (3.3, UI-11).
import * as pdfjs from 'pdfjs-dist';
import workerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
import type { PageSize, PdfLink, PdfRenderer, TextItem } from './renderer';

pdfjs.GlobalWorkerOptions.workerSrc = workerUrl;

export class PdfJsRenderer implements PdfRenderer {
  private doc: pdfjs.PDFDocumentProxy | null = null;
  private task: pdfjs.PDFDocumentLoadingTask | null = null;
  private sizes: PageSize[] = [];
  private textCache = new Map<number, TextItem[]>();

  async load(url: string): Promise<void> {
    const task = pdfjs.getDocument({
      url,
      disableAutoFetch: false,
      disableStream: false,
      enableXfa: false,
      // Polices standard non embarquées : rendu par le navigateur
      useSystemFonts: true,
    });
    this.task = task;
    this.doc = await task.promise;
    const sizes: PageSize[] = [];
    for (let i = 1; i <= this.doc.numPages; i++) {
      const p = await this.doc.getPage(i);
      const vp = p.getViewport({ scale: 1 });
      sizes.push({ width: vp.width, height: vp.height, rotation: p.rotate });
    }
    this.sizes = sizes;
  }
  get pageCount(): number {
    return this.doc?.numPages ?? 0;
  }
  pageSize(n: number): PageSize {
    return this.sizes[n - 1] ?? { width: 595.28, height: 841.89, rotation: 0 };
  }
  async render(n: number, scale: number, canvas: HTMLCanvasElement, signal?: AbortSignal): Promise<void> {
    if (!this.doc) return;
    const page = await this.doc.getPage(n);
    const vp = page.getViewport({ scale });
    canvas.width = Math.floor(vp.width);
    canvas.height = Math.floor(vp.height);
    const ctx = canvas.getContext('2d', { alpha: false })!;
    const task = page.render({ canvasContext: ctx, canvas, viewport: vp, background: '#ffffff' } as any);
    const abort = () => task.cancel();
    signal?.addEventListener('abort', abort);
    try {
      await task.promise;
    } finally {
      signal?.removeEventListener('abort', abort);
    }
  }
  async textLayer(n: number): Promise<TextItem[]> {
    const c = this.textCache.get(n);
    if (c) return c;
    if (!this.doc) return [];
    const page = await this.doc.getPage(n);
    const vp = page.getViewport({ scale: 1 });
    const tc = await page.getTextContent();
    const out: TextItem[] = [];
    for (const it of tc.items as any[]) {
      if (!it.str) continue;
      const [, , , d, e, f] = it.transform as number[];
      const h = Math.abs(d) || it.height || 10;
      // transform : origine bas-gauche ; conversion vers haut-gauche
      out.push({ str: it.str, x: e, y: vp.height - f - h * 0.8, width: it.width, height: h });
    }
    this.textCache.set(n, out);
    if (this.textCache.size > 12) this.textCache.delete(this.textCache.keys().next().value!);
    return out;
  }
  async links(n: number): Promise<PdfLink[]> {
    if (!this.doc) return [];
    const page = await this.doc.getPage(n);
    const vp = page.getViewport({ scale: 1 });
    const ann = await page.getAnnotations();
    const out: PdfLink[] = [];
    for (const a of ann as any[]) {
      if (a.subtype !== 'Link') continue;
      const [x1, y1, x2, y2] = a.rect as number[];
      const rect: [number, number, number, number] = [x1, vp.height - y2, x2 - x1, y2 - y1];
      if (a.url) out.push({ rect, target: { kind: 'external', url: a.url } });
      else if (a.dest) {
        const dest = typeof a.dest === 'string' ? await this.doc.getDestination(a.dest) : a.dest;
        if (dest && dest[0]) {
          const idx = await this.doc.getPageIndex(dest[0]);
          const ph = this.sizes[idx]?.height ?? 842;
          const y = typeof dest[3] === 'number' ? ph - dest[3] : null;
          out.push({ rect, target: { kind: 'internal', page: idx + 1, y } });
        }
      }
    }
    return out;
  }
  destroy(): void {
    void this.task?.destroy();
    this.task = null;
    this.doc = null;
    this.textCache.clear();
  }
}
