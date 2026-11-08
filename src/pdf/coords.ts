// SPDX-License-Identifier: GPL-3.0-or-later
// Coordonnées (PDF-05, PDF-06, 3.4.1 point 6) : points PDF (1/72 pouce), origine au coin supérieur gauche de
// la page, y vers le bas ; conversion écran, centimètres, rotation 0 et 90.

export const PT_PER_CM = 72 / 2.54;

export const ptToCm = (pt: number) => pt / PT_PER_CM;
export const cmToPt = (cm: number) => cm * PT_PER_CM;

/** "x = 4,21 cm, y = 9,63 cm" (virgule décimale, 2 décimales). */
export function formatCoords(xPt: number, yPt: number): string {
  const f = (v: number) => ptToCm(v).toFixed(2).replace('.', ',');
  return `x = ${f(xPt)} cm, y = ${f(yPt)} cm`;
}

/**
 * Point écran (relatif au coin de la page affichée, en pixels CSS) vers points PDF à origine haut-gauche.
 * `width`/`height` : taille de la page non tournée en points. La rotation de la page (0, 90, 180, 270) est
 * celle déclarée par le PDF : l'affichage est tourné, la coordonnée renvoyée est dans le repère de la page.
 */
export function screenToPdf(px: number, py: number, scale: number, page: { width: number; height: number; rotation: number }): { x: number; y: number } {
  const u = px / scale;
  const v = py / scale;
  switch (((page.rotation % 360) + 360) % 360) {
    case 90:
      return { x: v, y: page.height - u };
    case 180:
      return { x: page.width - u, y: page.height - v };
    case 270:
      return { x: page.width - v, y: u };
    default:
      return { x: u, y: v };
  }
}

/** Inverse de screenToPdf : point PDF (haut-gauche) vers pixels CSS dans la page affichée. */
export function pdfToScreen(x: number, y: number, scale: number, page: { width: number; height: number; rotation: number }): { x: number; y: number } {
  switch (((page.rotation % 360) + 360) % 360) {
    case 90:
      return { x: (page.height - y) * scale, y: x * scale };
    case 180:
      return { x: (page.width - x) * scale, y: (page.height - y) * scale };
    case 270:
      return { x: y * scale, y: (page.width - x) * scale };
    default:
      return { x: x * scale, y: y * scale };
  }
}

/** Origine bas-gauche (PDF.js `convertToPdfPoint`) vers origine haut-gauche du contrat. */
export const flipY = (yPdf: number, pageHeightPt: number) => pageHeightPt - yPdf;

/** Graduations d'une règle : tous les 5 mm, chiffres tous les centimètres (PDF-05). */
export function rulerTicks(lengthPt: number): { pt: number; kind: 'cm' | 'half' | 'mm' }[] {
  const out: { pt: number; kind: 'cm' | 'half' | 'mm' }[] = [];
  const mm = PT_PER_CM / 10;
  const n = Math.floor(lengthPt / mm + 1e-6);
  for (let i = 0; i <= n; i++) out.push({ pt: i * mm, kind: i % 10 === 0 ? 'cm' : i % 5 === 0 ? 'half' : 'mm' });
  return out;
}

/** Arrondi au pixel physique pour des filets nets (WIN-06). */
export const snap = (cssPx: number, dpr = typeof window !== 'undefined' ? window.devicePixelRatio : 1) => Math.round(cssPx * dpr) / dpr;

/** Zoom "Largeur du texte" : boîte englobante du texte de la page, repli 85 % (PDF-03). */
export function textWidthZoom(viewportPx: number, page: { width: number }, textBox: { x0: number; x1: number } | null, margin = 16): number {
  const w = textBox && textBox.x1 - textBox.x0 > page.width * 0.3 ? textBox.x1 - textBox.x0 + 24 : page.width * 0.85;
  return Math.max(0.25, Math.min(4, (viewportPx - margin) / w));
}
