// SPDX-License-Identifier: GPL-3.0-or-later
// Bogue d'intégration b : la page était coupée à gauche, sous la règle verticale, en "Largeur du texte"
// et après un repère SyncTeX (défilement horizontal qui centrait le repère).
import { describe, expect, it } from 'vitest';
import { revealHorizontally, textAlignScrollLeft, textWidthZoom } from '../../src/pdf/coords';

describe('défilement horizontal du volet PDF', () => {
  it('"Largeur du texte" : début et fin de la boîte de texte visibles avec 12 px de marge', () => {
    // Vue de 433 px (règle déjà exclue par clientWidth), page A4, texte de 71 à 524 pt.
    const PX = 96 / 72;
    const view = 433;
    const z = textWidthZoom(view + 24, { width: 595 * PX }, { x0: 71 * PX, x1: 524 * PX }, 24);
    const scale = z * PX;
    const pageW = 595 * scale;
    const innerW = Math.max(view, pageW + 24);
    const slotLeft = Math.round((innerW - pageW) / 2);
    const sl = textAlignScrollLeft(slotLeft, 71 * scale, 12, innerW - view);
    const textLeftInView = slotLeft + 71 * scale - sl;
    const textRightInView = slotLeft + 524 * scale - sl;
    expect(textLeftInView).toBeGreaterThanOrEqual(11);
    expect(textRightInView).toBeLessThanOrEqual(view - 11 + 24 * scale);
    expect(textLeftInView).toBeLessThan(14);
  });

  it('un repère déjà visible ne fait pas défiler horizontalement', () => {
    expect(revealHorizontally(0, 433, 60, 300, 24, 100)).toBeNull();
  });

  it("un repère à droite défile au minimum, sans masquer le début de la vue plus que nécessaire", () => {
    expect(revealHorizontally(0, 433, 300, 470, 24, 100)).toBe(61);
  });

  it('un repère plus large que la vue est aligné sur son début (lecture de gauche à droite)', () => {
    expect(revealHorizontally(80, 433, 20, 600, 24, 200)).toBe(0);
  });

  it('borné par le défilement maximal', () => {
    expect(revealHorizontally(0, 433, 700, 760, 24, 84)).toBe(84);
  });
});
