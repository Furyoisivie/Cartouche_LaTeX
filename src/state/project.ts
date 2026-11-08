// SPDX-License-Identifier: GPL-3.0-or-later
// Projet ouvert : informations, racine, plan, confiance (PRJ-*).
import { createStore, reconcile } from 'solid-js/store';
import * as ipc from '../ipc/commands';
import type { Outline, OutlineNode, ProjectInfo, RecentProject, RootInfo } from '../ipc/types';

interface ProjectState {
  info: ProjectInfo | null;
  outline: Outline | null;
  recent: RecentProject[];
  opening: boolean;
  trustDismissed: boolean;
}

const [project, setProject] = createStore<ProjectState>({
  info: null, outline: null, recent: [], opening: false, trustDismissed: false,
});
export { project };

export const root = () => project.info?.root ?? null;
export const rootRel = () => project.info?.root.rootRel ?? null;
export const isOpen = () => !!project.info;

export function setProjectInfo(info: ProjectInfo | null): void {
  setProject('info', info ? reconcile(info) : null);
}
export function setRoot(r: RootInfo): void {
  if (project.info) setProject('info', 'root', reconcile(r));
}
export function setOutline(o: Outline): void {
  setProject('outline', reconcile(o, { key: 'id' }));
}
export function setRecent(r: RecentProject[]): void {
  setProject('recent', r);
}
export function setOpening(v: boolean): void {
  setProject('opening', v);
}
export function dismissTrust(): void {
  setProject('trustDismissed', true);
}

export async function setTrust(trusted: boolean): Promise<void> {
  const info = await ipc.projectSetTrust({ trusted });
  setProjectInfo(info);
  setProject('trustDismissed', true);
}
export async function chooseRoot(rel: string | null): Promise<void> {
  const r = await ipc.projectSetRoot({ rel });
  setRoot(r);
}

// ---- Parcours du plan
export function walkOutline(nodes: readonly OutlineNode[], fn: (n: OutlineNode, depth: number) => void, depth = 0): void {
  for (const n of nodes) {
    fn(n, depth);
    walkOutline(n.children, fn, depth + 1);
  }
}
export function outlineLabels(): { label: string; rel: string; line: number }[] {
  const out: { label: string; rel: string; line: number }[] = [];
  if (!project.outline) return out;
  walkOutline(project.outline.nodes, (n) => {
    if (n.kind === 'label') out.push({ label: n.title, rel: n.rel, line: n.line });
    if ((n.kind === 'figure' || n.kind === 'table') && /\s{2}(\S+)$/.test(n.title)) {
      out.push({ label: n.title.match(/\s{2}(\S+)$/)![1], rel: n.rel, line: n.line });
    }
  });
  return out;
}
/** Section contenant (rel, line) : la dernière section rencontrée avant cette position dans l'ordre du plan. */
export function sectionAt(rel: string, line: number): OutlineNode | null {
  let best: OutlineNode | null = null;
  if (!project.outline) return null;
  walkOutline(project.outline.nodes, (n) => {
    if (n.rel === rel && n.line <= line && ['part', 'chapter', 'section', 'subsection', 'subsubsection', 'paragraph'].includes(n.kind)) {
      if (!best || n.line >= best.line) best = n;
    }
  });
  return best;
}
