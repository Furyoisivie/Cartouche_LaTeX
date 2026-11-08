// SPDX-License-Identifier: GPL-3.0-or-later
// Règles graduées 16 px (élément signature, UX 1.3, PDF-05) : centimètres sur la page réelle, origine au
// coin supérieur gauche de la page sous le pointeur (ou courante), graduation tous les 5 mm, chiffres tous
// les centimètres, alignées au pixel physique. Dessinées sur canvas (net à toutes les échelles Windows).
import { createEffect, onCleanup, onMount } from 'solid-js';
import { PT_PER_CM } from './coords';

export interface RulerGeometry {
  /** Origine de la page en pixels CSS, relative à la zone de rendu */
  left: number;
  top: number;
  /** Pixels CSS par point PDF */
  scale: number;
  widthPt: number;
  heightPt: number;
  /** Repères triangulaires (SyncTeX, coordonnées copiées) en points PDF */
  markX: number | null;
  markY: number | null;
}

function css(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

function drawRuler(canvas: HTMLCanvasElement, orient: 'h' | 'v', g: RulerGeometry | null): void {
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth;
  const h = canvas.clientHeight;
  if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }
  const ctx = canvas.getContext('2d')!;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  if (!g) return;
  const tick = css('--fg-3') || '#858D98';
  const strong = css('--line-strong') || '#3A4048';
  const accent = css('--accent') || '#4FB3C4';
  const font = `500 ${Math.round(9 * dpr)}px ${css('--f-cond') || 'sans-serif'}`;
  const len = orient === 'h' ? w : h;
  const origin = orient === 'h' ? g.left : g.top;
  const pageLenPt = orient === 'h' ? g.widthPt : g.heightPt;
  const pxPerMm = (PT_PER_CM / 10) * g.scale;
  // Zone de la page légèrement teintée sur la règle
  ctx.fillStyle = 'rgba(127,127,127,0.06)';
  const p0 = Math.round(origin * dpr);
  const p1 = Math.round((origin + pageLenPt * g.scale) * dpr);
  if (orient === 'h') ctx.fillRect(p0, 0, p1 - p0, canvas.height);
  else ctx.fillRect(0, p0, canvas.width, p1 - p0);
  // Graduations : tous les 5 mm (et chaque mm si la place le permet), chiffres chaque cm
  const minor = pxPerMm >= 3.2 ? 1 : 5;
  const first = Math.ceil(-origin / pxPerMm / minor) * minor;
  const last = Math.floor((len - origin) / pxPerMm);
  const labelStep = pxPerMm * 10 < 22 ? 2 : 1;
  ctx.fillStyle = tick;
  ctx.font = font;
  ctx.textBaseline = 'top';
  const thick = Math.max(1, Math.round(dpr));
  for (let mm = first; mm <= last; mm += minor) {
    const pos = Math.round((origin + mm * pxPerMm) * dpr);
    const isCm = mm % 10 === 0;
    const isHalf = mm % 5 === 0;
    const L = Math.round((isCm ? 7 : isHalf ? 4 : 2) * dpr);
    if (orient === 'h') ctx.fillRect(pos, canvas.height - L, thick, L);
    else ctx.fillRect(canvas.width - L, pos, L, thick);
    if (isCm && (mm / 10) % labelStep === 0 && mm >= 0) {
      const t = String(mm / 10);
      if (orient === 'h') ctx.fillText(t, pos + Math.round(3 * dpr), Math.round(1 * dpr));
      else {
        ctx.save();
        ctx.translate(Math.round(1 * dpr), pos + Math.round(2 * dpr));
        ctx.fillText(t, 0, 0);
        ctx.restore();
      }
    }
  }
  // Bords de page
  ctx.fillStyle = strong;
  if (orient === 'h') {
    ctx.fillRect(p0, 0, thick, canvas.height);
    ctx.fillRect(p1, 0, thick, canvas.height);
  } else {
    ctx.fillRect(0, p0, canvas.width, thick);
    ctx.fillRect(0, p1, canvas.width, thick);
  }
  // Repère triangulaire
  const mark = orient === 'h' ? g.markX : g.markY;
  if (mark !== null) {
    const m = Math.round((origin + mark * g.scale) * dpr);
    ctx.fillStyle = accent;
    ctx.beginPath();
    if (orient === 'h') {
      ctx.moveTo(m - 4 * dpr, canvas.height - 6 * dpr);
      ctx.lineTo(m + 4 * dpr, canvas.height - 6 * dpr);
      ctx.lineTo(m, canvas.height);
    } else {
      ctx.moveTo(canvas.width - 6 * dpr, m - 4 * dpr);
      ctx.lineTo(canvas.width - 6 * dpr, m + 4 * dpr);
      ctx.lineTo(canvas.width, m);
    }
    ctx.fill();
  }
}

export function Ruler(props: { orient: 'h' | 'v'; geometry: RulerGeometry | null; themeKey: string }) {
  let canvas!: HTMLCanvasElement;
  const draw = () => drawRuler(canvas, props.orient, props.geometry);
  onMount(() => {
    const ro = new ResizeObserver(draw);
    ro.observe(canvas);
    const mq = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
    mq.addEventListener('change', draw);
    onCleanup(() => {
      ro.disconnect();
      mq.removeEventListener('change', draw);
    });
  });
  createEffect(() => {
    void props.themeKey;
    void props.geometry;
    draw();
  });
  return <canvas ref={canvas} class={`ruler ${props.orient}`} aria-hidden="true" />;
}
