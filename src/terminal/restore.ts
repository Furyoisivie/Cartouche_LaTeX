// SPDX-License-Identifier: GPL-3.0-or-later
// Restauration des sessions de terminal (PRJ-08, B-1 de la revue). `.cartouche/workspace.json` fait
// partie du dossier ouvert : son contenu n'est jamais une ligne de commande. On n'y enregistre que
// l'identifiant du profil et, le cas échéant, l'index de l'entrée du sous-menu ; à la lecture, seuls les
// profils connus du cœur sont retenus, et rien n'est lancé sans un clic de l'utilisateur.
import type { TerminalProfile } from '../ipc/types';

export interface SavedTerminal {
  profileId: string;
  /** Index dans `TerminalProfile.submenu`, ou null pour la commande par défaut du profil. */
  submenu: number | null;
}

export interface RestoreItem {
  profileId: string;
  label: string;
  /** Arguments issus du sous-menu du profil résolu par le cœur (jamais du fichier). */
  args: string[] | null;
}

export const MAX_RESTORE = 6;

const sameArgs = (a: readonly string[], b: readonly string[]) => a.length === b.length && a.every((x, i) => x === b[i]);

/** Entrée enregistrée pour un onglet : index du sous-menu si ses arguments en proviennent. */
export function toSaved(profileId: string, args: string[] | null, profiles: readonly TerminalProfile[]): SavedTerminal {
  const p = profiles.find((x) => x.id === profileId);
  if (!args || !p) return { profileId, submenu: null };
  const i = p.submenu.findIndex((s) => sameArgs(s.args, args));
  return { profileId, submenu: i >= 0 ? i : null };
}

/** Lecture défensive de `workspace.terminal.profiles` : accepte l'ancien format (`args`) sans jamais
 *  en reprendre les arguments, ignore les profils inconnus et les index hors limites. */
export function parseSaved(raw: unknown): SavedTerminal[] {
  if (!Array.isArray(raw)) return [];
  const out: SavedTerminal[] = [];
  for (const x of raw) {
    if (!x || typeof x !== 'object') continue;
    const id = (x as { profileId?: unknown }).profileId;
    if (typeof id !== 'string' || !id || id.length > 64) continue;
    const s = (x as { submenu?: unknown }).submenu;
    out.push({ profileId: id, submenu: Number.isInteger(s) && (s as number) >= 0 ? (s as number) : null });
    if (out.length >= MAX_RESTORE) break;
  }
  return out;
}

/** Plan de restauration proposé à l'utilisateur : profils disponibles seulement. */
export function restorePlan(saved: readonly SavedTerminal[], profiles: readonly TerminalProfile[]): RestoreItem[] {
  const out: RestoreItem[] = [];
  for (const s of saved) {
    const p = profiles.find((x) => x.id === s.profileId);
    if (!p || !p.available) continue;
    const sub = s.submenu === null ? undefined : p.submenu[s.submenu];
    out.push({ profileId: p.id, label: sub ? sub.label : p.label, args: sub ? [...sub.args] : null });
  }
  return out;
}
