// SPDX-License-Identifier: GPL-3.0-or-later
/** Regroupe les appels par trame d'animation (flux de jetons, redimensionnements). */
export function rafBatch(fn: () => void): () => void {
  let pending = false;
  return () => {
    if (pending) return;
    pending = true;
    requestAnimationFrame(() => {
      pending = false;
      fn();
    });
  };
}
export const nextFrame = () => new Promise<void>((r) => requestAnimationFrame(() => r()));
