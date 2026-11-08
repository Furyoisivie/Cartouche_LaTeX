// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from 'vitest';
import { comboOf, isAltGrCharacter, normalizeCombo, logicalCode } from '../../src/keyboard/keymap';
import { azertyAltGr } from '../../src/keyboard/layouts/azertyFr';
import { comboLabel, useStaticLayout } from '../../src/keyboard/labels';
import { computeBindings, resolve, setBindings } from '../../src/keyboard/dispatcher';
import { TEXSTUDIO_BINDINGS } from '../../src/keyboard/defaults.texstudio';
import { vscodeBindings } from '../../src/keyboard/defaults.vscode';
import { registerCommands } from '../../src/palette/commandRegistry';

const ev = (o: Partial<KeyboardEvent> & { code: string; key: string }) =>
  ({ ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...o }) as KeyboardEvent;

describe('normalisation des combinaisons', () => {
  it('ordonne les modificateurs Ctrl+Alt+Shift+Meta', () => {
    expect(normalizeCombo('shift+ctrl+p')).toBe('Ctrl+Shift+KeyP');
    expect(normalizeCombo('alt+ctrl+shift+f')).toBe('Ctrl+Alt+Shift+KeyF');
    expect(normalizeCombo('ctrl+m ctrl+a')).toBe('Ctrl+KeyM Ctrl+KeyA');
    expect(normalizeCombo('Ctrl+1')).toBe('Ctrl+Digit1');
  });
  it('construit la combinaison depuis un événement', () => {
    expect(comboOf(ev({ code: 'KeyP', key: 'P', ctrlKey: true, shiftKey: true }))).toBe('Ctrl+Shift+KeyP');
    expect(comboOf(ev({ code: 'F5', key: 'F5' }))).toBe('F5');
    expect(comboOf(ev({ code: 'Backquote', key: '²', ctrlKey: true }))).toBe('Ctrl+Backquote');
  });
  it('AZERTY : une lettre reste la lettre (Ctrl+A sur la touche A), la ponctuation suit la position', () => {
    // Touche physique KeyQ produit "a" en AZERTY
    expect(logicalCode({ code: 'KeyQ', key: 'a' })).toBe('KeyA');
    // Touche physique Semicolon produit "m" en AZERTY
    expect(logicalCode({ code: 'Semicolon', key: 'm' })).toBe('KeyM');
    // Touche physique KeyM produit "," en AZERTY : c'est la virgule, pas M
    expect(logicalCode({ code: 'KeyM', key: ',' })).toBe('Comma');
    // Ctrl+. (correction rapide) : position physique Period
    expect(logicalCode({ code: 'Period', key: ':' })).toBe('Period');
    expect(logicalCode({ code: 'Backquote', key: '²' })).toBe('Backquote');
  });
});

describe('règle AltGr (KEY-04)', () => {
  it('les 11 caractères AltGr AZERTY ne sont jamais des raccourcis', () => {
    const chars = Object.entries(azertyAltGr);
    expect(chars.length).toBeGreaterThanOrEqual(11);
    for (const [code, key] of chars) {
      expect(isAltGrCharacter(ev({ code, key, ctrlKey: true, altKey: true })), `${code} -> ${key}`).toBe(true);
    }
  });
  it('Ctrl+Alt+J (lettre identique à la touche) reste un raccourci', () => {
    expect(isAltGrCharacter(ev({ code: 'KeyJ', key: 'j', ctrlKey: true, altKey: true }))).toBe(false);
    expect(isAltGrCharacter(ev({ code: 'ArrowUp', key: 'ArrowUp', ctrlKey: true, altKey: true }))).toBe(false);
    expect(isAltGrCharacter(ev({ code: 'KeyE', key: '€', ctrlKey: false, altKey: true }))).toBe(false);
  });
});

describe('libellés AZERTY / QWERTY (KEY-03)', () => {
  it('Ctrl+Backquote : Ctrl+² en AZERTY, Ctrl+` en QWERTY', () => {
    useStaticLayout('azertyFr');
    expect(comboLabel('Ctrl+Backquote')).toBe('Ctrl+²');
    expect(comboLabel('Alt+BracketRight')).toBe('Alt+$');
    useStaticLayout('qwertyUs');
    expect(comboLabel('Ctrl+Backquote')).toBe('Ctrl+`');
    expect(comboLabel('Ctrl+KeyM Ctrl+KeyA')).toBe('Ctrl+M, Ctrl+A');
    expect(comboLabel('Shift+F5')).toBe('Shift+F5');
  });
});

describe('profils et résolution par portée (KEY-01, KEY-02)', () => {
  registerCommands(
    [...new Set([...TEXSTUDIO_BINDINGS, ...vscodeBindings(false)].map((b) => b.command))].map((id) => ({ id, title: id, category: 'Édition' as const, run: () => true })),
  );
  it('carte TeXstudio : identifiants et portées', () => {
    const find = (k: string) => TEXSTUDIO_BINDINGS.filter((b) => b.key === k).map((b) => `${b.command}@${b.when}`);
    expect(find('F5')).toContain('compile.build@global');
    expect(find('Ctrl+KeyK')).toContain('edit.deleteLine@editor');
    expect(find('Ctrl+Shift+KeyP')).toContain('palette.commands@global');
    expect(find('Ctrl+Alt+KeyI')).toContain('ai.open@global');
    expect(find('Ctrl+Enter')).toContain('latex.newline@editor');
    expect(find('Ctrl+Alt+KeyK')).toContain('v1.inlineEdit@editor');
  });
  it('profil VS Code : différences UX 9.5', () => {
    const vs = vscodeBindings(true);
    const has = (cmd: string, k: string) => vs.some((b) => b.command === cmd && b.key === k);
    expect(has('compile.build', 'Ctrl+Enter')).toBe(true);
    expect(has('latex.newline', 'Ctrl+Enter')).toBe(false);
    expect(has('edit.deleteLine', 'Ctrl+KeyK')).toBe(false);
    expect(has('edit.replace', 'Ctrl+KeyH')).toBe(true);
    expect(has('search.project', 'Ctrl+Shift+KeyF')).toBe(true);
    expect(has('latex.textbf', 'Ctrl+KeyB')).toBe(true);
    const lw = vscodeBindings(false);
    expect(lw.some((b) => b.command === 'latex.textbf' && b.key === 'Ctrl+KeyL Ctrl+KeyB')).toBe(true);
    expect(lw.some((b) => b.command === 'view.toggleSide' && b.key === 'Ctrl+KeyB')).toBe(true);
  });
  it('résolution : diff > éditeur > global, accords à deux temps', () => {
    setBindings(computeBindings('texstudio', []));
    expect(resolve('Escape', ['diff', 'editor', 'global']).binding?.command).toBe('diff.rejectAll');
    expect(resolve('Ctrl+KeyF', ['editor', 'global']).binding?.command).toBe('edit.find');
    expect(resolve('Ctrl+KeyF', ['pdf', 'global']).binding?.command).toBe('pdf.find');
    expect(resolve('F5', ['terminal', 'global']).binding?.command).toBe('compile.build');
    expect(resolve('Ctrl+Alt+KeyP', ['editor', 'global']).prefix).toBe(true);
    expect(resolve('KeyJ', ['editor', 'global'], undefined, 'Ctrl+Alt+KeyP').binding?.command).toBe('edit.matchingBracket');
    // Raccourcis v1 réservés mais jamais exécutés
    expect(resolve('Ctrl+Alt+KeyK', ['editor', 'global']).binding).toBeNull();
  });
  it('remappage : remplace la combinaison, null supprime', () => {
    const b = computeBindings('texstudio', [{ command: 'compile.build', key: 'Ctrl+KeyB', when: 'global' }, { command: 'edit.deleteLine', key: null, when: null }]);
    expect(b.some((x) => x.command === 'compile.build' && x.key === 'F5')).toBe(false);
    expect(b.some((x) => x.command === 'compile.build' && x.key === 'Ctrl+KeyB')).toBe(true);
    expect(b.some((x) => x.command === 'edit.deleteLine')).toBe(false);
  });
});
