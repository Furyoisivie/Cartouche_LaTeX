// SPDX-License-Identifier: GPL-3.0-or-later
// I-5 de la revue : un échec d'import de l'hôte xterm est affiché et l'appel suivant réessaie.
import { describe, expect, it, vi } from 'vitest';

const notified: string[] = [];
// Dépendances d'interface du module de commandes, sans intérêt ici.
vi.mock('../../src/commands/view', () => ({ focusEditor: () => undefined }));
vi.mock('../../src/components/Dialog', () => ({ ask: async () => ({ id: 'cancel' }) }));
vi.mock('../../src/state/notifications', () => ({ notify: (_l: string, m: string) => notified.push(m) }));

describe("import paresseux de l'hôte xterm", () => {
  it("réessaie après un échec et l'affiche", async () => {
    // Premier import : le module échoue à l'évaluation (cas freezePrototype de l'intégration).
    vi.doMock('../../src/terminal/XtermHost', () => {
      throw new TypeError("Cannot assign to read only property 'toString' of object");
    });
    const { xtermHost } = await import('../../src/commands/terminal');
    await expect(xtermHost()).rejects.toBeTruthy();
    expect(notified.some((m) => m.startsWith('Chargement du terminal impossible'))).toBe(true);
    // Le module redevient importable : le même `xtermHost` réessaie au lieu de rendre l'échec mémorisé.
    vi.doUnmock('../../src/terminal/XtermHost');
    vi.doMock('../../src/terminal/XtermHost', () => ({ focusSession: () => 'ok' }));
    const host = (await xtermHost()) as unknown as { focusSession: () => string };
    expect(host.focusSession()).toBe('ok');
  });
});
