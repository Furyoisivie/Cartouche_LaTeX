// SPDX-License-Identifier: GPL-3.0-or-later
// Prompts système (AI-10), versionnés : toute modification incrémente PROMPT_VERSION et l'instantané de test.
import type { ChatMessage, Diagnostic } from '../ipc/types';
import type { ContextPart } from './context';

export const PROMPT_VERSION = 1;

export const SYSTEM_PROMPT = `Tu es l'assistant LaTeX intégré à Cartouche, un éditeur LaTeX de bureau.
Réponds en français, de façon concise et technique.
Consignes :
- Donne le code LaTeX dans des blocs \`\`\`latex ; un bloc par modification, prêt à remplacer la sélection ou la plage indiquée.
- N'invente pas de paquets ni de commandes. Si une commande exige un paquet, signale le \`\\usepackage{...}\` nécessaire.
- Respecte les macros et environnements définis dans le préambule et les fichiers .sty du projet.
- Si le contexte ne suffit pas, dis-le au lieu de supposer.
Le contexte fourni est balisé (<fichier>, <selection>, <erreur>, <preambule>).`;

export const FIX_SCHEMA = {
  type: 'object',
  properties: {
    explanation: { type: 'string' },
    edits: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          file: { type: 'string' },
          startLine: { type: 'integer' },
          endLine: { type: 'integer' },
          replacement: { type: 'string' },
        },
        required: ['file', 'startLine', 'endLine', 'replacement'],
      },
    },
    packagesRequired: { type: 'array', items: { type: 'string' } },
  },
  required: ['explanation', 'edits', 'packagesRequired'],
} as const;

export function contextBlock(parts: ContextPart[]): string {
  return parts.length ? `\n\n<contexte>\n${parts.map((p) => p.text).join('\n')}\n</contexte>` : '';
}

export function buildMessages(history: ChatMessage[], userText: string, parts: ContextPart[]): ChatMessage[] {
  return [{ role: 'system', content: SYSTEM_PROMPT }, ...history, { role: 'user', content: userText + contextBlock(parts) }];
}

export function explainPrompt(d: Diagnostic): string {
  const loc = d.file?.rel ? `${d.file.rel}:${d.line}` : 'le journal';
  return `Explique cette erreur de compilation (${loc}) et comment la corriger :\n${d.message}`;
}
export function fixPrompt(d: Diagnostic): string {
  const loc = d.file?.rel ? `${d.file.rel}:${d.line}` : 'journal';
  return `Corrige l'erreur suivante (${loc}). Réponds uniquement avec l'objet JSON demandé : explanation, edits (file, startLine, endLine, replacement : lignes complètes de remplacement), packagesRequired.\n${d.message}`;
}
