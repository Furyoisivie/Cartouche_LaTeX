// SPDX-License-Identifier: GPL-3.0-or-later
// Bogue d'intégration c : un caractère multi-octets (espace insécable C2 A0, « À », « € ») coupé entre deux
// messages du canal ne doit jamais être décodé en Latin-1 ("Â ") ni remplacé par U+FFFD.
import { describe, expect, it } from 'vitest';
import { Terminal } from '@xterm/xterm';
import { ptyDataToBytes } from '../../src/ipc/channels';

const write = (t: Terminal, d: Uint8Array | string) => new Promise<void>((r) => t.write(d, r));
const line0 = (t: Terminal) => t.buffer.active.getLine(0)!.translateToString(true);

describe('flux UTF-8 découpé', () => {
  const text = '{À \\qty 12 €}';
  const bytes = new TextEncoder().encode(text);

  it('canal PTY binaire : chaque coupure possible, deux messages ArrayBuffer', async () => {
    for (let cut = 1; cut < bytes.length; cut++) {
      const t = new Terminal({ cols: 80, rows: 2, allowProposedApi: true });
      const a = bytes.slice(0, cut).buffer;
      const b = bytes.slice(cut).buffer;
      await write(t, ptyDataToBytes(a));
      await write(t, ptyDataToBytes(b));
      expect(line0(t), `coupure à l'octet ${cut}`).toBe(text);
      t.dispose();
    }
  });

  it('rattachement : tampon texte puis octets du caractère coupé et suite par le canal', async () => {
    const t = new Terminal({ cols: 80, rows: 2 });
    const euro = new TextEncoder().encode('€');
    await write(t, '{À '); // backlog (chaîne, PtyAttachResult.backlog)
    await write(t, ptyDataToBytes(euro.slice(0, 2).buffer)); // reste envoyé en tête du canal
    await write(t, ptyDataToBytes(euro.slice(2).buffer));
    expect(line0(t)).toBe('{À €');
    t.dispose();
  });

  it('repli texte (CARTOUCHE_PTY_TEXT=1) : chaînes transmises telles quelles', () => {
    expect(ptyDataToBytes('À €')).toBe('À €');
  });

  it('un décodage Latin-1 produirait la mosaïque observée (garde-fou du test)', () => {
    const latin1 = Array.from(new TextEncoder().encode('À '), (b) => String.fromCharCode(b)).join('');
    expect(latin1).toContain('Ã');
    expect(new TextDecoder().decode(new TextEncoder().encode('{ '))).not.toContain('Â');
  });
});
