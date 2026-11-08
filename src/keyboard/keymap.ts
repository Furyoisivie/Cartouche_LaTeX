// SPDX-License-Identifier: GPL-3.0-or-later
// Format des combinaisons (3.4.4) : modificateurs dans l'ordre Ctrl+Alt+Shift+Meta puis KeyboardEvent.code,
// accords séparés par une espace ("Ctrl+KeyM Ctrl+KeyA").
//
// Interprétation retenue pour KEY-03 : les touches de ponctuation et les chiffres sont liés à la position
// physique (`code`). Pour les lettres latines, le code est déduit de `event.key` quand celui-ci est une
// lettre a-z, afin que Ctrl+A reste « la touche A » en AZERTY (sinon Ctrl+A serait sur la touche Q).
import type { KeyScope } from '../ipc/types';

export interface Binding {
  command: string;
  key: string;
  when: KeyScope;
  /** Argument éventuel passé à la commande */
  args?: unknown;
  /** Ne correspond que si la touche produit ce caractère (ex. Ctrl+/ seulement si "/" sans Maj) */
  char?: string;
}

const MOD_ORDER = ['Ctrl', 'Alt', 'Shift', 'Meta'] as const;
const MODIFIER_CODES = new Set([
  'ControlLeft', 'ControlRight', 'AltLeft', 'AltRight', 'ShiftLeft', 'ShiftRight', 'MetaLeft', 'MetaRight', 'OSLeft', 'OSRight', 'CapsLock',
]);

export function isModifierOnly(e: Pick<KeyboardEvent, 'code' | 'key'>): boolean {
  return MODIFIER_CODES.has(e.code) || ['Control', 'Alt', 'Shift', 'Meta', 'AltGraph', 'CapsLock'].includes(e.key);
}

/** Code logique de la touche (voir en-tête). */
const LETTER_POSITIONS = /^(Key[A-Z]|Semicolon|Quote|BracketLeft|BracketRight|Comma)$/;
const PUNCT_CODE: Record<string, string> = { ',': 'Comma', ';': 'Semicolon', '.': 'Period', '/': 'Slash', "'": 'Quote', '[': 'BracketLeft', ']': 'BracketRight', '-': 'Minus', '=': 'Equal', '`': 'Backquote' };
export function logicalCode(e: Pick<KeyboardEvent, 'code' | 'key'>): string {
  if (e.key && e.key.length === 1) {
    const k = e.key.toLowerCase();
    if (k >= 'a' && k <= 'z' && (e.code === '' || LETTER_POSITIONS.test(e.code))) return 'Key' + k.toUpperCase();
    // Touche de lettre QWERTY qui produit une ponctuation dans la disposition active (AZERTY : M -> ",") :
    // elle ne doit pas se confondre avec la lettre, on la rattache à la ponctuation produite.
    if (/^Key[A-Z]$/.test(e.code) && PUNCT_CODE[e.key]) return PUNCT_CODE[e.key];
  }
  return e.code || e.key;
}

export function comboOf(e: Pick<KeyboardEvent, 'code' | 'key' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey'>): string {
  const parts: string[] = [];
  if (e.ctrlKey) parts.push('Ctrl');
  if (e.altKey) parts.push('Alt');
  if (e.shiftKey) parts.push('Shift');
  if (e.metaKey) parts.push('Meta');
  parts.push(logicalCode(e));
  return parts.join('+');
}

/** Normalise une combinaison écrite à la main ("shift+ctrl+p" -> "Ctrl+Shift+KeyP"). */
export function normalizeCombo(s: string): string {
  return s
    .trim()
    .split(/\s+/)
    .map((chord) => {
      const parts = chord.split('+').filter(Boolean);
      const mods = new Set<string>();
      let key = '';
      for (const p of parts) {
        const lp = p.toLowerCase();
        if (lp === 'ctrl' || lp === 'control') mods.add('Ctrl');
        else if (lp === 'alt') mods.add('Alt');
        else if (lp === 'shift' || lp === 'maj') mods.add('Shift');
        else if (lp === 'meta' || lp === 'win' || lp === 'cmd') mods.add('Meta');
        else key = p;
      }
      if (/^[a-z]$/i.test(key)) key = 'Key' + key.toUpperCase();
      else if (/^[0-9]$/.test(key)) key = 'Digit' + key;
      return [...MOD_ORDER.filter((m) => mods.has(m)), key].join('+');
    })
    .join(' ');
}

/**
 * Règle AltGr (KEY-04) : sous Windows, AltGr arrive comme Ctrl+Alt. Si la combinaison produit un caractère
 * imprimable dans la disposition active, ce caractère est tapé et la combinaison n'est jamais un raccourci.
 * Une lettre identique à sa touche (Ctrl+Alt+J donnant "j") n'est pas un caractère AltGr.
 */
export function isAltGrCharacter(e: Pick<KeyboardEvent, 'ctrlKey' | 'altKey' | 'key' | 'code'>): boolean {
  if (!(e.ctrlKey && e.altKey)) return false;
  const k = e.key;
  if (!k || [...k].length !== 1) return false;
  const cp = k.codePointAt(0)!;
  if (cp < 0x20 || (cp >= 0x7f && cp < 0xa0)) return false;
  if (e.code.startsWith('Key') && k.toLowerCase() === e.code.slice(3).toLowerCase()) return false;
  if (e.code.startsWith('Digit') && k === e.code.slice(5)) return false;
  if (k === ' ') return false;
  return true;
}

export function splitChords(key: string): string[] {
  return key.split(' ').filter(Boolean);
}
