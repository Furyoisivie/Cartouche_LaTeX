// SPDX-License-Identifier: GPL-3.0-or-later
// Icônes : Lucide (ISC) importé à l'unité, trait 1,5 px, extrémités carrées (UX 2.7). Quelques glyphes
// propres à Cartouche (marque, structure, règle, thème, disposition, historique) reprennent les tracés de la
// maquette, dessinés dans le même style.
import {
  ArrowDown, Bell, BookOpen, Braces, Check, ChevronDown, ChevronRight, ChevronUp, Circle, Columns2, Copy, Crosshair,
  Download, Ellipsis, ExternalLink, File, FilePlus, Files, Folder, FolderOpen, Image, Info, Maximize2, Menu, Minimize2,
  Minus, MoveHorizontal, Play, Plug, Plus, RefreshCw, Rows2, Search, SendHorizontal, SlidersHorizontal, Square,
  SquareTerminal, Table, Tag, TriangleAlert, X, Equal, Expand, CornerDownLeft,
} from 'lucide';
import { type JSX, splitProps } from 'solid-js';

type IconNode = [tag: string, attrs: Record<string, string | number | undefined>][];
const p = (d: string): [string, Record<string, string>] => ['path', { d }];

const CUSTOM: Record<string, IconNode> = {
  brand: [p('M3 5h18v14H3z'), p('M3 13h18'), p('M11 13v6'), p('M15 16h6')],
  outline: [p('M4 4v15'), p('M4 7h4'), p('M4 13h4'), p('M4 19h4'), p('M11 7h9'), p('M11 13h9'), p('M11 19h6')],
  ruler: [p('M3 8h18v8H3z'), p('M7 8v3'), p('M11 8v4'), p('M15 8v3'), p('M19 8v4')],
  theme: [['circle', { cx: 12, cy: 12, r: 8 }], p('M12 4v16'), p('M12 6h4M12 9h6.5M12 12h8M12 15h6.5M12 18h4')],
  layout: [p('M3 4h18v16H3z'), p('M9 4v16'), p('M15 4v11'), p('M9 15h12')],
  history: [p('M4 12a8 8 0 1 0 2.4-5.7'), p('M4 4v4h4'), p('M12 8v4l3 2')],
  env: [p('M4 5h16v14H4z'), p('M4 9h16')],
  select: [p('M4 8V4h4'), p('M16 4h4v4'), p('M20 16v4h-4'), p('M8 20H4v-4'), p('M9 12h6')],
  width: [p('M3 12h18'), p('M7 8l-4 4 4 4'), p('M17 8l4 4-4 4')],
  page: [p('M6 3h12v18H6z')],
  pageWidth: [p('M6 3h12v18H6z'), p('M2 12h4'), p('M18 12h4')],
  sigma: [p('M18 5H6l6 7-6 7h12')],
};

const LUCIDE: Record<string, IconNode> = {
  files: Files as IconNode, search: Search as IconNode, tag: Tag as IconNode, braces: Braces as IconNode,
  book: BookOpen as IconNode, plug: Plug as IconNode, sliders: SlidersHorizontal as IconNode, play: Play as IconNode,
  chev: ChevronDown as IconNode, chevr: ChevronRight as IconNode, up: ChevronUp as IconNode, x: X as IconNode,
  split: Columns2 as IconNode, splitH: Rows2 as IconNode, more: Ellipsis as IconNode, minus: Minus as IconNode,
  plus: Plus as IconNode, target: Crosshair as IconNode, move: MoveHorizontal as IconNode, file: File as IconNode,
  alert: TriangleAlert as IconNode, term: SquareTerminal as IconNode, copy: Copy as IconNode, bell: Bell as IconNode,
  send: SendHorizontal as IconNode, eq: Equal as IconNode, table: Table as IconNode, folder: Folder as IconNode,
  folderOpen: FolderOpen as IconNode, filePlus: FilePlus as IconNode, refresh: RefreshCw as IconNode,
  check: Check as IconNode, maximize: Maximize2 as IconNode, minimize: Minimize2 as IconNode,
  down: ArrowDown as IconNode, image: Image as IconNode, menu: Menu as IconNode, download: Download as IconNode,
  circle: Circle as IconNode, info: Info as IconNode, square: Square as IconNode, expand: Expand as IconNode,
  external: ExternalLink as IconNode, enter: CornerDownLeft as IconNode,
};

export type IconName = keyof typeof CUSTOM | keyof typeof LUCIDE;

export function Icon(props: { name: IconName | string; size?: number; class?: string; style?: JSX.CSSProperties; title?: string }) {
  const [local] = splitProps(props, ['name', 'size', 'class', 'style', 'title']);
  const node = () => CUSTOM[local.name] ?? LUCIDE[local.name] ?? [];
  const s = () => local.size ?? 16;
  return (
    <svg
      class={`i ${local.class ?? ''}`}
      viewBox="0 0 24 24"
      width={s()}
      height={s()}
      style={{ width: `${s()}px`, height: `${s()}px`, ...(local.style ?? {}) }}
      aria-hidden={local.title ? undefined : 'true'}
      role={local.title ? 'img' : undefined}
      innerHTML={(local.title ? `<title>${local.title}</title>` : '') + node().map(([tag, attrs]) => `<${tag} ${Object.entries(attrs).filter(([k]) => k !== 'key').map(([k, v]) => `${k}="${v}"`).join(' ')}/>`).join('')}
    />
  );
}

/** Glyphe d'état (forme + couleur, jamais la couleur seule). */
export function Glyph(props: { kind: 'ok' | 'warn' | 'err' | 'info' | 'idle' | 'live'; size?: number; class?: string; title?: string }) {
  return (
    <span
      class={`g g-${props.kind} ${props.class ?? ''}`}
      style={props.size ? { width: `${props.size}px`, height: `${props.size}px` } : undefined}
      role={props.title ? 'img' : undefined}
      aria-label={props.title}
    />
  );
}
