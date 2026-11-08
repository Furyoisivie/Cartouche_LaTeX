// SPDX-License-Identifier: GPL-3.0-or-later
// Coloration UX 2.3 : couleurs lues dans les variables CSS (aucune reconfiguration au changement de thème).
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { tags } from '@lezer/highlight';
import { latexTags as t } from './latexLanguage';

export const latexHighlightStyle = HighlightStyle.define([
  { tag: t.command, color: 'var(--sx-cmd)' },
  { tag: t.structure, color: 'var(--sx-cmd)', fontWeight: '600' },
  { tag: t.envName, color: 'var(--sx-env)' },
  { tag: t.packageName, color: 'var(--sx-env)' },
  { tag: t.math, color: 'var(--sx-math)' },
  { tag: t.mathCommand, color: 'var(--sx-math)' },
  { tag: t.key, color: 'var(--sx-key)' },
  { tag: t.number, color: 'var(--sx-num)' },
  { tag: t.special, color: 'var(--sx-spec)' },
  { tag: t.labelName, textDecoration: 'underline dotted var(--fg-3)', textUnderlineOffset: '3px' },
  { tag: tags.comment, color: 'var(--sx-com)', fontStyle: 'italic' },
  { tag: tags.bracket, color: 'var(--fg-2)' },
]);

export const latexHighlighting = syntaxHighlighting(latexHighlightStyle);
