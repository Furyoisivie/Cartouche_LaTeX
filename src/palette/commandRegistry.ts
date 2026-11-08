// SPDX-License-Identifier: GPL-3.0-or-later
// Registre des commandes nommées (identifiants stables, PAL-03). Les modules de src/commands/ y enregistrent
// leurs commandes ; la palette, les menus, le répartiteur clavier et les infobulles le consultent.
import { createSignal } from 'solid-js';

export type Category =
  | 'Fichier' | 'Édition' | 'Affichage' | 'LaTeX' | 'Maths' | 'Compiler' | 'Terminal' | 'IA' | 'Aide'
  | 'Navigation' | 'PDF' | 'SyncTeX' | 'Diff' | 'Développeur' | 'Disposition' | 'Problèmes';

export interface Command {
  id: string;
  title: string;
  category: Category;
  /** Exécute la commande. Renvoie `false` si elle n'a rien fait (la touche est alors laissée au composant). */
  run: (args?: unknown) => unknown;
  /** Raison d'indisponibilité, ou null si disponible. */
  disabled?: () => string | null;
  /** Masquée de la palette (commandes internes ou v1). */
  hidden?: boolean;
  keywords?: string;
}

const commands = new Map<string, Command>();
const [version, setVersion] = createSignal(0);
export const registryVersion = version;

export function registerCommand(c: Command): void {
  commands.set(c.id, c);
  setVersion((v) => v + 1);
}
export function registerCommands(cs: Command[]): void {
  for (const c of cs) commands.set(c.id, c);
  setVersion((v) => v + 1);
}
export function getCommand(id: string): Command | undefined {
  return commands.get(id);
}
export function allCommands(): Command[] {
  version();
  return [...commands.values()];
}

// ---- Fréquence d'usage (tri de la palette) et récentes
const usage = new Map<string, { n: number; at: number }>();
let recent: string[] = [];
try {
  const raw = localStorage.getItem('cartouche:palette-usage');
  if (raw) {
    const parsed = JSON.parse(raw) as { usage: [string, { n: number; at: number }][]; recent: string[] };
    parsed.usage.forEach(([k, v]) => usage.set(k, v));
    recent = parsed.recent ?? [];
  }
} catch {
  /* stockage indisponible */
}
function persistUsage() {
  try {
    localStorage.setItem('cartouche:palette-usage', JSON.stringify({ usage: [...usage.entries()], recent }));
  } catch {
    /* ignoré */
  }
}
export function usageScore(id: string): number {
  const u = usage.get(id);
  if (!u) return 0;
  const ageH = (Date.now() - u.at) / 3_600_000;
  return u.n / (1 + ageH / 24);
}
export function recentCommands(): string[] {
  return recent;
}

export function runCommand(id: string, args?: unknown, opts: { track?: boolean } = {}): unknown {
  const c = commands.get(id);
  if (!c) {
    console.warn('Commande inconnue :', id);
    return false;
  }
  const reason = c.disabled?.();
  if (reason) return false;
  if (opts.track) {
    const u = usage.get(id) ?? { n: 0, at: 0 };
    usage.set(id, { n: u.n + 1, at: Date.now() });
    recent = [id, ...recent.filter((x) => x !== id)].slice(0, 5);
    persistUsage();
  }
  try {
    return c.run(args);
  } catch (e) {
    console.error(`Commande ${id} :`, e);
    return false;
  }
}
