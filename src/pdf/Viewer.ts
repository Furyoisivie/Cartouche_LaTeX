// SPDX-License-Identifier: GPL-3.0-or-later
// Visionneuse PDF impérative (PDF-01 à PDF-09, SYN-08) :
// - rendu paresseux des pages visibles plus une de part et d'autre, DPR plafonné, cache de bitmaps borné ;
// - rechargement en double tampon : nouveau document chargé et pages visibles rendues hors écran, puis
//   échange en une trame ; page courante, décalage relatif et zoom conservés ;
// - repère SyncTeX (cadre, lignes de rappel, fondu), SyncTeX inverse, copie des coordonnées en cm.
// Le zoom 1 correspond à la taille réelle (1 pt = 1/72 pouce à 96 ppp CSS).
import type { PdfRect } from '../ipc/types';
import type { PageSize, PdfLink, PdfRenderer, TextItem } from './renderer';
import { revealHorizontally, screenToPdf, textAlignScrollLeft, textWidthZoom } from './coords';

export const PX_PER_PT = 96 / 72;
const GAP = 12;
const PAD_TOP = 12;
const NUM_H = 16;

export type Fit = 'actual' | 'pageWidth' | 'textWidth' | 'page' | 'custom';

export interface ViewerOptions {
  maxDpr: () => number;
  cachePages: () => number;
  scrollMode: () => 'continuous' | 'page';
  reduceMotion: () => boolean;
  markerMs: () => number;
  inverseTrigger: () => 'ctrlClick' | 'doubleClick';
  onPage(page: number, count: number): void;
  onZoom(zoom: number, fit: Fit): void;
  onGeometry(): void;
  onInverse(page: number, x: number, y: number, wordHint: string | null): void;
  onCopyCoords(page: number, x: number, y: number): void;
  onExternalLink(url: string): void;
  onLoaded(pageCount: number, buildId: string): void;
  onError(message: string): void;
  onFindResult(hits: number, index: number): void;
}

interface Slot {
  n: number;
  el: HTMLDivElement;
  canvas: HTMLCanvasElement | null;
  overlay: HTMLDivElement;
  top: number;
  left: number;
  width: number;
  height: number;
  renderedScale: number;
  abort: AbortController | null;
  links: PdfLink[] | null;
}

interface DocState {
  renderer: PdfRenderer;
  buildId: string;
  sizes: PageSize[];
  inner: HTMLDivElement;
  slots: Slot[];
  /** Boîte de texte (points PDF) mesurée par le dernier ajustement "Largeur du texte". */
  textBox: { page: number; x0: number; x1: number } | null;
}

export class Viewer {
  private doc: DocState | null = null;
  private loadSeq = 0;
  private zoom = 1;
  private fit: Fit = 'textWidth';
  private renderQueued = false;
  private lru: number[] = [];
  private pointerPage = 1;
  private markerTimers: ReturnType<typeof setTimeout>[] = [];
  private find: { q: string; hits: { page: number; x: number; y: number; w: number; h: number }[]; index: number } | null = null;
  private ro: ResizeObserver;
  private lastWidth = 0;

  constructor(readonly scroller: HTMLDivElement, private o: ViewerOptions) {
    scroller.addEventListener('scroll', () => this.onScroll(), { passive: true });
    scroller.addEventListener('wheel', (e) => this.onWheel(e), { passive: false });
    scroller.addEventListener('mousedown', (e) => this.onMouseDown(e));
    scroller.addEventListener('dblclick', (e) => this.onDblClick(e));
    scroller.addEventListener('mousemove', (e) => this.onMouseMove(e), { passive: true });
    this.ro = new ResizeObserver(() => {
      const w = scroller.clientWidth;
      if (Math.abs(w - this.lastWidth) < 2) return;
      this.lastWidth = w;
      if (this.doc && this.fit !== 'custom' && this.fit !== 'actual') void this.applyFit(this.fit, true);
      else this.scheduleRender();
    });
    this.ro.observe(scroller);
  }

  get pageCount() {
    return this.doc?.sizes.length ?? 0;
  }
  get buildId() {
    return this.doc?.buildId ?? null;
  }
  get scale() {
    return this.zoom * PX_PER_PT;
  }
  currentZoom() {
    return this.zoom;
  }

  // ------------------------------------------------------------------ chargement en double tampon
  async load(url: string, buildId: string, opts: { initialZoom?: number; initialFit?: Fit; initialPage?: number } = {}): Promise<void> {
    const seq = ++this.loadSeq;
    const { PdfJsRenderer } = await import('./pdfjsRenderer');
    const r = new PdfJsRenderer();
    try {
      await r.load(url);
    } catch (e) {
      r.destroy();
      if (seq === this.loadSeq) this.o.onError(`Lecture du PDF impossible : ${(e as Error).message}`);
      return;
    }
    if (seq !== this.loadSeq) return r.destroy();
    const sizes = Array.from({ length: r.pageCount }, (_, i) => r.pageSize(i + 1));
    // Position à conserver
    const keep = this.doc ? this.positionAnchor() : { page: opts.initialPage ?? 1, frac: 0, xFrac: 0 };
    const first = !this.doc;
    if (first) {
      if (opts.initialZoom) this.zoom = opts.initialZoom;
      this.fit = opts.initialFit ?? this.fit;
    }
    const inner = document.createElement('div');
    inner.className = 'pdf-inner';
    const next: DocState = { renderer: r, buildId, sizes, inner, slots: [], textBox: null };
    if (first && this.fit !== 'custom') this.zoom = await this.computeFit(this.fit, next, keep.page);
    this.layout(next);
    // Rend hors écran les pages qui seront visibles après l'échange
    const page = Math.min(keep.page, sizes.length);
    const targetTop = next.slots[page - 1].top + keep.frac * next.slots[page - 1].height - this.anchorOffset();
    const visible = this.visibleRange(next, targetTop);
    inner.style.visibility = 'hidden';
    inner.style.position = 'absolute';
    inner.style.left = '0';
    inner.style.top = '0';
    this.scroller.appendChild(inner);
    await Promise.all(visible.map((n) => this.renderSlot(next, next.slots[n - 1])));
    if (seq !== this.loadSeq) {
      inner.remove();
      return r.destroy();
    }
    // Échange en une trame. La position est relue au moment de l'échange : l'utilisateur (ou un repère
    // SyncTeX) a pu faire défiler l'ancien document pendant le chargement.
    requestAnimationFrame(() => {
      const old = this.doc;
      const now = old ? this.positionAnchor() : keep;
      const np = Math.min(now.page, sizes.length);
      const swapTop = next.slots[np - 1].top + now.frac * next.slots[np - 1].height - this.anchorOffset();
      inner.style.position = '';
      inner.style.visibility = '';
      this.doc = next;
      this.scroller.scrollTop = Math.max(0, swapTop);
      // En "Largeur du texte", la page est plus large que la vue : on aligne la boîte de texte plutôt que
      // de reprendre une fraction de défilement qui couperait le début des lignes (bogue b).
      if (this.fit === 'textWidth' && this.alignTextBox(next)) {
        /* aligné */
      } else this.scroller.scrollLeft = now.xFrac * Math.max(0, inner.scrollWidth - this.scroller.clientWidth);
      if (old) {
        old.inner.remove();
        old.renderer.destroy();
      }
      this.lru = visible.slice();
      // Le repère SyncTeX éventuellement affiché sur l'ancien document est redessiné sur le nouveau.
      this.redrawMarker();
      this.clearFind();
      this.o.onLoaded(sizes.length, buildId);
      this.o.onZoom(this.zoom, this.fit);
      this.onScroll();
      this.scheduleRender();
    });
  }

  /** Point d'ancrage : page sous la ligne des 30 %, fraction verticale dans la page. */
  private positionAnchor(): { page: number; frac: number; xFrac: number } {
    const d = this.doc!;
    const y = this.scroller.scrollTop + this.anchorOffset();
    const s = d.slots.find((x) => y < x.top + x.height + GAP) ?? d.slots[d.slots.length - 1];
    const maxX = Math.max(1, d.inner.scrollWidth - this.scroller.clientWidth);
    return { page: s.n, frac: Math.max(0, Math.min(1, (y - s.top) / s.height)), xFrac: this.scroller.scrollLeft / maxX };
  }
  private anchorOffset() {
    return this.scroller.clientHeight * 0.3;
  }

  private layout(d: DocState): void {
    const scale = this.scale;
    const cw = this.scroller.clientWidth;
    let y = PAD_TOP;
    let maxW = 0;
    for (const sz of d.sizes) maxW = Math.max(maxW, (sz.rotation % 180 ? sz.height : sz.width) * scale);
    const innerW = Math.max(cw, maxW + 2 * GAP);
    d.inner.style.width = `${innerW}px`;
    const existing = new Map(d.slots.map((s) => [s.n, s]));
    d.slots = d.sizes.map((sz, i) => {
      const w = (sz.rotation % 180 ? sz.height : sz.width) * scale;
      const h = (sz.rotation % 180 ? sz.width : sz.height) * scale;
      let s = existing.get(i + 1);
      if (!s) {
        const el = document.createElement('div');
        el.className = 'pdf-page';
        el.dataset.page = String(i + 1);
        const overlay = document.createElement('div');
        overlay.className = 'pdf-overlay';
        el.appendChild(overlay);
        const num = document.createElement('div');
        num.className = 'pdf-pageno';
        num.textContent = String(i + 1);
        el.appendChild(num);
        d.inner.appendChild(el);
        s = { n: i + 1, el, canvas: null, overlay, top: 0, left: 0, width: 0, height: 0, renderedScale: 0, abort: null, links: null };
      }
      s.top = y;
      s.left = Math.round((innerW - w) / 2);
      s.width = w;
      s.height = h;
      s.el.style.cssText = `top:${s.top}px;left:${s.left}px;width:${w}px;height:${h}px`;
      if (s.canvas) {
        s.canvas.style.width = `${w}px`;
        s.canvas.style.height = `${h}px`;
      }
      y += h + NUM_H + GAP;
      return s;
    });
    d.inner.style.height = `${y + 40}px`;
    if (this.o.scrollMode() === 'page') this.scroller.classList.add('snap');
    else this.scroller.classList.remove('snap');
  }

  private visibleRange(d: DocState, top = this.scroller.scrollTop): number[] {
    const bottom = top + this.scroller.clientHeight;
    const vis = d.slots.filter((s) => s.top + s.height >= top && s.top <= bottom).map((s) => s.n);
    if (!vis.length) return [1];
    const lo = Math.max(1, vis[0] - 1);
    const hi = Math.min(d.slots.length, vis[vis.length - 1] + 1);
    const out: number[] = [];
    for (let i = lo; i <= hi; i++) out.push(i);
    return out;
  }

  private async renderSlot(d: DocState, s: Slot): Promise<void> {
    const dpr = Math.min(window.devicePixelRatio || 1, this.o.maxDpr());
    const want = this.scale * dpr;
    if (s.canvas && Math.abs(s.renderedScale - want) < 0.001) return;
    s.abort?.abort();
    const ac = new AbortController();
    s.abort = ac;
    const c = document.createElement('canvas');
    c.style.width = `${s.width}px`;
    c.style.height = `${s.height}px`;
    try {
      await d.renderer.render(s.n, want, c, ac.signal);
    } catch {
      return;
    }
    if (ac.signal.aborted) return;
    if (s.canvas) s.canvas.replaceWith(c);
    else s.el.insertBefore(c, s.overlay);
    s.canvas = c;
    s.renderedScale = want;
    s.abort = null;
  }

  private scheduleRender(): void {
    if (this.renderQueued) return;
    this.renderQueued = true;
    requestAnimationFrame(() => {
      this.renderQueued = false;
      const d = this.doc;
      if (!d) return;
      const vis = this.visibleRange(d);
      for (const n of vis) {
        void this.renderSlot(d, d.slots[n - 1]);
        this.lru = [n, ...this.lru.filter((x) => x !== n)];
      }
      // Cache de bitmaps borné (pdf.bitmapCachePages)
      const max = Math.max(2, this.o.cachePages());
      for (const n of this.lru.slice(max)) {
        const s = d.slots[n - 1];
        if (s?.canvas && !vis.includes(n)) {
          s.canvas.width = 0;
          s.canvas.height = 0;
          s.canvas.remove();
          s.canvas = null;
          s.renderedScale = 0;
        }
      }
      this.lru = this.lru.slice(0, max);
    });
  }

  private onScroll(): void {
    const d = this.doc;
    if (!d) return;
    const y = this.scroller.scrollTop + this.anchorOffset();
    const cur = d.slots.find((s) => y < s.top + s.height + GAP)?.n ?? d.slots.length;
    this.o.onPage(cur, d.slots.length);
    this.o.onGeometry();
    this.scheduleRender();
  }

  // ------------------------------------------------------------------ zoom et ajustements
  private async computeFit(f: Fit, d: DocState, page: number): Promise<number> {
    const sz = d.sizes[Math.max(0, Math.min(page, d.sizes.length) - 1)] ?? { width: 595, height: 842, rotation: 0 };
    const w = (sz.rotation % 180 ? sz.height : sz.width) * PX_PER_PT;
    const h = (sz.rotation % 180 ? sz.width : sz.height) * PX_PER_PT;
    const cw = this.scroller.clientWidth - 2 * GAP;
    const ch = this.scroller.clientHeight - 2 * GAP - NUM_H;
    switch (f) {
      case 'actual': return 1;
      case 'pageWidth': return Math.max(0.25, cw / w);
      case 'page': return Math.max(0.25, Math.min(cw / w, ch / h));
      case 'textWidth': {
        let box: { x0: number; x1: number } | null = null;
        try {
          const items = await d.renderer.textLayer(page);
          const xs = items.filter((t) => t.str.trim() && t.width > 2);
          if (xs.length > 3) box = { x0: Math.min(...xs.map((t) => t.x)), x1: Math.max(...xs.map((t) => t.x + t.width)) };
        } catch {
          /* repli 85 % */
        }
        d.textBox = box && box.x1 - box.x0 > sz.width * 0.3 ? { page, ...box } : null;
        return textWidthZoom(cw + 2 * GAP, { width: sz.width * PX_PER_PT }, box ? { x0: box.x0 * PX_PER_PT, x1: box.x1 * PX_PER_PT } : null, 2 * GAP);
      }
      default: return this.zoom;
    }
  }
  async applyFit(f: Fit, keepFit = false): Promise<void> {
    const d = this.doc;
    if (!d) {
      this.fit = f;
      return;
    }
    const page = this.positionAnchor().page;
    const z = await this.computeFit(f, d, page);
    this.setZoom(z, keepFit || f !== 'custom' ? f : 'custom');
    if (f === 'textWidth') this.alignTextBox(d);
  }

  /** Mode "Largeur du texte" : la page est plus large que la vue. Place le début de la boîte de texte
   *  juste à droite de la règle verticale, ou, sans boîte mesurée (page de titre, repli 85 %), centre
   *  la page pour rogner les deux marges à parts égales. */
  private alignTextBox(d: DocState): boolean {
    const max = Math.max(0, d.inner.scrollWidth - this.scroller.clientWidth);
    if (max === 0) return false;
    const box = d.textBox;
    const s = box ? d.slots[Math.min(box.page, d.slots.length) - 1] : undefined;
    // Même marge que celle retenue par textWidthZoom (12 px de part et d'autre de la boîte).
    this.scroller.scrollLeft = box && s ? textAlignScrollLeft(s.left, box.x0 * this.scale, GAP, max) : Math.round(max / 2);
    return true;
  }
  setZoom(z: number, fit: Fit = 'custom', focal?: { x: number; y: number }): void {
    z = Math.max(0.25, Math.min(4, z));
    const d = this.doc;
    this.fit = fit;
    if (!d || Math.abs(z - this.zoom) < 0.0005) {
      this.zoom = z;
      this.o.onZoom(this.zoom, this.fit);
      return;
    }
    const fx = focal?.x ?? this.scroller.clientWidth / 2;
    const fy = focal?.y ?? this.anchorOffset();
    const contentX = (this.scroller.scrollLeft + fx) / this.zoom;
    const contentY = (this.scroller.scrollTop + fy - PAD_TOP) / this.zoom;
    this.zoom = z;
    this.layout(d);
    this.scroller.scrollLeft = contentX * z - fx;
    this.scroller.scrollTop = contentY * z + PAD_TOP - fy;
    this.redrawMarker();
    this.renderFindHits();
    this.o.onZoom(this.zoom, this.fit);
    this.onScroll();
  }
  private onWheel(e: WheelEvent): void {
    if (!e.ctrlKey) return;
    e.preventDefault();
    const r = this.scroller.getBoundingClientRect();
    const factor = Math.exp(-e.deltaY * 0.002);
    this.setZoom(this.zoom * factor, 'custom', { x: e.clientX - r.left, y: e.clientY - r.top });
  }

  // ------------------------------------------------------------------ navigation
  gotoPage(n: number, smooth = false): void {
    const d = this.doc;
    if (!d) return;
    const s = d.slots[Math.max(1, Math.min(n, d.slots.length)) - 1];
    this.scrollTo(s.top - PAD_TOP, smooth);
  }
  private scrollTo(top: number, smooth: boolean, left?: number): void {
    const sc = this.scroller;
    const from = sc.scrollTop;
    const fromL = sc.scrollLeft;
    if (!smooth || this.o.reduceMotion()) {
      sc.scrollTop = top;
      if (left !== undefined) sc.scrollLeft = left;
      return;
    }
    const t0 = performance.now();
    const step = (t: number) => {
      const k = Math.min(1, (t - t0) / 120);
      const e = 1 - (1 - k) * (1 - k);
      sc.scrollTop = from + (top - from) * e;
      if (left !== undefined) sc.scrollLeft = fromL + (left - fromL) * e;
      if (k < 1) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }

  /** Géométrie d'une page en pixels relatifs au scroller (règles). */
  pageRect(n?: number): { n: number; left: number; top: number; scale: number; size: PageSize } | null {
    const d = this.doc;
    if (!d) return null;
    const p = n ?? this.pointerPage;
    const s = d.slots[Math.max(1, Math.min(p, d.slots.length)) - 1];
    return { n: s.n, left: s.left - this.scroller.scrollLeft, top: s.top - this.scroller.scrollTop, scale: this.scale, size: d.sizes[s.n - 1] };
  }
  setPointerPage(n: number) {
    this.pointerPage = n;
  }
  currentPage(): number {
    const d = this.doc;
    if (!d) return 1;
    const y = this.scroller.scrollTop + this.anchorOffset();
    return d.slots.find((s) => y < s.top + s.height + GAP)?.n ?? d.slots.length;
  }

  // ------------------------------------------------------------------ repère SyncTeX avant (SYN-08)
  private marker: { rects: PdfRect[]; label: string } | null = null;
  markerGeometry(): { page: number; x: number; y: number } | null {
    const m = this.marker;
    if (!m || !this.doc) return null;
    const r = m.rects[0];
    return { page: r.page, x: r.x, y: r.y };
  }
  showRects(rects: PdfRect[], label: string, silent = false): void {
    const d = this.doc;
    if (!d || !rects.length) return;
    const r = rects[0];
    const s = d.slots[r.page - 1];
    if (!s) return;
    const scale = this.scale;
    const targetTop = s.top + r.y * scale - this.scroller.clientHeight * 0.3;
    // Défilement horizontal seulement si le repère sort de la vue, et au minimum : ne jamais couper le
    // début des lignes pour centrer une équation (bogue b).
    const targetLeft = revealHorizontally(this.scroller.scrollLeft, this.scroller.clientWidth, s.left + r.x * scale, s.left + (r.x + r.width) * scale, 24, Math.max(0, d.inner.scrollWidth - this.scroller.clientWidth));
    const visible = s.top + r.y * scale >= this.scroller.scrollTop && s.top + (r.y + r.height) * scale <= this.scroller.scrollTop + this.scroller.clientHeight;
    if (silent) {
      if (!visible) this.scrollTo(targetTop, false);
      return;
    }
    const far = Math.abs(this.currentPage() - r.page) > 3;
    this.scrollTo(targetTop, !far, targetLeft ?? undefined);
    this.marker = { rects, label };
    this.redrawMarker();
    this.markerTimers.forEach(clearTimeout);
    const hold = this.o.reduceMotion() ? 1600 : this.o.markerMs();
    this.markerTimers = [
      setTimeout(() => {
        if (this.o.reduceMotion()) return this.clearMarker();
        this.doc?.inner.querySelectorAll('.sync').forEach((el) => el.classList.add('fading'));
        this.markerTimers.push(setTimeout(() => this.clearMarker(), 420));
      }, hold),
    ];
    this.o.onGeometry();
  }
  private clearMarker(): void {
    this.marker = null;
    this.doc?.inner.querySelectorAll('.sync').forEach((el) => el.remove());
    this.o.onGeometry();
  }
  private redrawMarker(): void {
    const d = this.doc;
    if (!d) return;
    d.inner.querySelectorAll('.sync').forEach((el) => el.remove());
    if (!this.marker) return;
    const scale = this.scale;
    this.marker.rects.forEach((r, i) => {
      const s = d.slots[r.page - 1];
      if (!s) return;
      const el = document.createElement('div');
      el.className = 'sync';
      const pad = 2;
      el.style.cssText = `left:${r.x * scale - pad}px;top:${r.y * scale - pad}px;width:${r.width * scale + 2 * pad}px;height:${r.height * scale + 2 * pad}px`;
      if (i === 0) {
        el.innerHTML = `<span class="lh" style="width:${s.left + r.x * scale + 4000}px"></span><span class="lv"></span><span class="tag"></span>`;
        (el.querySelector('.tag') as HTMLElement).textContent = this.marker!.label;
      }
      s.overlay.appendChild(el);
    });
  }

  // ------------------------------------------------------------------ souris : inverse, coordonnées, liens
  private hit(e: MouseEvent): { slot: Slot; x: number; y: number } | null {
    const d = this.doc;
    if (!d) return null;
    const el = (e.target as HTMLElement).closest('.pdf-page') as HTMLElement | null;
    if (!el) return null;
    const slot = d.slots[Number(el.dataset.page) - 1];
    const r = el.getBoundingClientRect();
    const p = screenToPdf(e.clientX - r.left, e.clientY - r.top, this.scale, d.sizes[slot.n - 1]);
    return { slot, x: p.x, y: p.y };
  }
  private async wordAt(page: number, x: number, y: number): Promise<string | null> {
    const d = this.doc;
    if (!d) return null;
    let items: TextItem[] = [];
    try {
      items = await d.renderer.textLayer(page);
    } catch {
      return null;
    }
    const it = items.find((t) => x >= t.x && x <= t.x + t.width && y >= t.y - 2 && y <= t.y + t.height + 2);
    if (!it) return null;
    const k = Math.max(0, Math.min(it.str.length - 1, Math.floor(((x - it.x) / Math.max(1, it.width)) * it.str.length)));
    const m = [...it.str.matchAll(/[\p{L}\p{N}_-]+/gu)].find((w) => (w.index ?? 0) <= k && (w.index ?? 0) + w[0].length > k);
    return m ? m[0] : null;
  }
  private onMouseMove(e: MouseEvent): void {
    const el = (e.target as HTMLElement).closest?.('.pdf-page') as HTMLElement | null;
    if (el) {
      const n = Number(el.dataset.page);
      if (n !== this.pointerPage) {
        this.pointerPage = n;
        this.o.onGeometry();
      }
    }
  }
  private onMouseDown(e: MouseEvent): void {
    if (e.button !== 0) return;
    const h = this.hit(e);
    if (!h) return;
    if (e.ctrlKey && e.shiftKey) {
      e.preventDefault();
      this.o.onCopyCoords(h.slot.n, h.x, h.y);
      return;
    }
    if (e.ctrlKey && this.o.inverseTrigger() === 'ctrlClick') {
      e.preventDefault();
      void this.wordAt(h.slot.n, h.x, h.y).then((w) => this.o.onInverse(h.slot.n, h.x, h.y, w));
      return;
    }
    if (!e.ctrlKey && !e.shiftKey && !e.altKey) void this.followLink(h.slot, h.x, h.y);
  }
  private onDblClick(e: MouseEvent): void {
    if (this.o.inverseTrigger() !== 'doubleClick') return;
    const h = this.hit(e);
    if (!h) return;
    e.preventDefault();
    void this.wordAt(h.slot.n, h.x, h.y).then((w) => this.o.onInverse(h.slot.n, h.x, h.y, w));
  }
  private async followLink(slot: Slot, x: number, y: number): Promise<void> {
    const d = this.doc;
    if (!d) return;
    if (!slot.links) slot.links = await d.renderer.links(slot.n).catch(() => []);
    const l = slot.links.find((k) => x >= k.rect[0] && x <= k.rect[0] + k.rect[2] && y >= k.rect[1] && y <= k.rect[1] + k.rect[3]);
    if (!l) return;
    if (l.target.kind === 'external') this.o.onExternalLink(l.target.url);
    else {
      const s = d.slots[l.target.page - 1];
      this.scrollTo(s.top + (l.target.y ?? 0) * this.scale - 24, true);
    }
  }

  // ------------------------------------------------------------------ recherche (PDF-08)
  async findText(q: string, dir: 1 | -1 = 1): Promise<void> {
    const d = this.doc;
    if (!d) return;
    if (!q) return this.clearFind();
    if (!this.find || this.find.q !== q) {
      const hits: { page: number; x: number; y: number; w: number; h: number }[] = [];
      const ql = q.toLowerCase();
      for (let n = 1; n <= d.sizes.length; n++) {
        const items = await d.renderer.textLayer(n).catch(() => [] as TextItem[]);
        for (const it of items) {
          const s = it.str.toLowerCase();
          let i = s.indexOf(ql);
          while (i >= 0) {
            const cw = it.width / Math.max(1, it.str.length);
            hits.push({ page: n, x: it.x + i * cw, y: it.y, w: Math.max(4, q.length * cw), h: it.height });
            i = s.indexOf(ql, i + ql.length);
          }
        }
      }
      const cur = this.currentPage();
      const start = Math.max(0, hits.findIndex((h) => h.page >= cur));
      this.find = { q, hits, index: hits.length ? start : -1 };
    } else if (this.find.hits.length) {
      this.find.index = (this.find.index + dir + this.find.hits.length) % this.find.hits.length;
    }
    this.renderFindHits();
    const f = this.find;
    this.o.onFindResult(f.hits.length, f.index);
    const h = f.hits[f.index];
    if (h) {
      const s = d.slots[h.page - 1];
      this.scrollTo(s.top + h.y * this.scale - this.scroller.clientHeight * 0.3, false);
    }
  }
  clearFind(): void {
    this.find = null;
    this.doc?.inner.querySelectorAll('.pdf-hit').forEach((el) => el.remove());
    this.o.onFindResult(0, -1);
  }
  private renderFindHits(): void {
    const d = this.doc;
    if (!d) return;
    d.inner.querySelectorAll('.pdf-hit').forEach((el) => el.remove());
    if (!this.find) return;
    const scale = this.scale;
    this.find.hits.forEach((h, i) => {
      const s = d.slots[h.page - 1];
      const el = document.createElement('div');
      el.className = 'pdf-hit' + (i === this.find!.index ? ' cur' : '');
      el.style.cssText = `left:${h.x * scale}px;top:${h.y * scale}px;width:${h.w * scale}px;height:${h.h * scale}px`;
      s.overlay.appendChild(el);
    });
  }

  rerender(): void {
    const d = this.doc;
    if (!d) return;
    for (const s of d.slots) s.renderedScale = 0;
    this.layout(d);
    this.scheduleRender();
  }
  focus(): void {
    this.scroller.focus();
  }
  destroy(): void {
    this.ro.disconnect();
    this.markerTimers.forEach(clearTimeout);
    if (this.doc) {
      this.doc.renderer.destroy();
      this.doc.inner.remove();
    }
    this.doc = null;
  }
}
