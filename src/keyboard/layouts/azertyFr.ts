// SPDX-License-Identifier: GPL-3.0-or-later
// Table statique AZERTY français (Windows, KLID 0000040C) : code physique -> caractère non modifié.
// Repli quand navigator.keyboard.getLayoutMap() est indisponible (section 2, point 3).
export const azertyFr: Record<string, string> = {
  Backquote: '²', Digit1: '&', Digit2: 'é', Digit3: '"', Digit4: "'", Digit5: '(', Digit6: '-', Digit7: 'è',
  Digit8: '_', Digit9: 'ç', Digit0: 'à', Minus: ')', Equal: '=',
  KeyQ: 'a', KeyW: 'z', KeyE: 'e', KeyR: 'r', KeyT: 't', KeyY: 'y', KeyU: 'u', KeyI: 'i', KeyO: 'o', KeyP: 'p',
  BracketLeft: '^', BracketRight: '$',
  KeyA: 'q', KeyS: 's', KeyD: 'd', KeyF: 'f', KeyG: 'g', KeyH: 'h', KeyJ: 'j', KeyK: 'k', KeyL: 'l', Semicolon: 'm',
  Quote: 'ù', Backslash: '*',
  IntlBackslash: '<', KeyZ: 'w', KeyX: 'x', KeyC: 'c', KeyV: 'v', KeyB: 'b', KeyN: 'n', KeyM: ',', Comma: ';',
  Period: ':', Slash: '!',
};
/** Caractères AltGr AZERTY (pour les tests de la règle KEY-04). */
export const azertyAltGr: Record<string, string> = {
  Digit2: '~', Digit3: '#', Digit4: '{', Digit5: '[', Digit6: '|', Digit7: '`', Digit8: '\\', Digit9: '^',
  Digit0: '@', Minus: ']', Equal: '}', KeyE: '€',
};
