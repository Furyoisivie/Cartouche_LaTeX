// SPDX-License-Identifier: GPL-3.0-or-later
// Registre des cellules de la barre d'état (UX 3.9). Les cellules v1 (FIM, MCP) sont déclarées et
// masquées au MVP, pour que l'ordre et la priorité restent stables.
export type CellId =
  | 'compile' | 'recipe' | 'root' | 'diagnostics' | 'auto' | 'chord' | 'transient'
  | 'cursor' | 'indent' | 'encoding' | 'eol' | 'lang' | 'ollama' | 'fim' | 'mcp' | 'bell';

export interface CellDef { id: CellId; side: 'left' | 'right'; /** Masquée sous 1366 px (menu "...") */ optional?: boolean; lot: 'mvp' | 'v1'; focus?: boolean; }

export const STATUS_CELLS: CellDef[] = [
  { id: 'compile', side: 'left', lot: 'mvp', focus: true },
  { id: 'recipe', side: 'left', lot: 'mvp' },
  { id: 'root', side: 'left', lot: 'mvp' },
  { id: 'diagnostics', side: 'left', lot: 'mvp' },
  { id: 'auto', side: 'left', lot: 'mvp', optional: true },
  { id: 'chord', side: 'left', lot: 'mvp' },
  { id: 'transient', side: 'left', lot: 'mvp' },
  { id: 'cursor', side: 'right', lot: 'mvp', focus: true },
  { id: 'indent', side: 'right', lot: 'mvp', optional: true },
  { id: 'encoding', side: 'right', lot: 'mvp' },
  { id: 'eol', side: 'right', lot: 'mvp', optional: true },
  { id: 'lang', side: 'right', lot: 'mvp', optional: true },
  { id: 'fim', side: 'right', lot: 'v1' },
  { id: 'mcp', side: 'right', lot: 'v1' },
  { id: 'ollama', side: 'right', lot: 'mvp' },
  { id: 'bell', side: 'right', lot: 'mvp' },
];
