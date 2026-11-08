// SPDX-License-Identifier: GPL-3.0-or-later
// Fil d'Ariane (22 px, masqué en mode compact et sous 820 px de haut) : dossier / fichier / section / environnement.
import { For, Show, createMemo } from 'solid-js';
import { openMenu } from '../components/Menu';
import { cursor, openFile, bufferState } from '../state/editors';
import { project, sectionAt, walkOutline } from '../state/project';
import { fileList } from '../state/files';

export function Breadcrumb(props: { rel: string }) {
  const parts = () => props.rel.split('/');
  const section = createMemo(() => sectionAt(props.rel, cursor().line));
  const env = createMemo(() => {
    const st = bufferState(props.rel);
    if (!st) return null;
    const line = Math.min(cursor().line, st.doc.lines);
    const text = st.doc.sliceString(0, st.doc.line(line).to);
    const stack: string[] = [];
    for (const m of text.matchAll(/\\(begin|end)\{([^}]+)\}/g)) {
      if (m[1] === 'begin') stack.push(m[2]);
      else {
        const i = stack.lastIndexOf(m[2]);
        if (i >= 0) stack.splice(i, 1);
      }
    }
    return stack.filter((e) => e !== 'document').pop() ?? null;
  });
  const siblings = (dir: string) => fileList().filter((f) => (f.rel.includes('/') ? f.rel.slice(0, f.rel.lastIndexOf('/')) : '') === dir);
  const sections = () => {
    const out: { title: string; rel: string; line: number }[] = [];
    if (project.outline) walkOutline(project.outline.nodes, (n) => {
      if (n.rel === props.rel && ['chapter', 'section', 'subsection', 'subsubsection'].includes(n.kind)) out.push({ title: n.title, rel: n.rel, line: n.line });
    });
    return out;
  };
  return (
    <div class="crumbs" aria-label="Fil d'Ariane">
      <For each={parts()}>
        {(p, i) => (
          <>
            <Show when={i() > 0}><span class="s">/</span></Show>
            <button
              class="crumb"
              classList={{ b: i() === parts().length - 1 }}
              onClick={(e) => {
                const dir = parts().slice(0, i() + (i() === parts().length - 1 ? 0 : 1)).join('/');
                const list = siblings(i() === parts().length - 1 ? parts().slice(0, -1).join('/') : dir);
                openMenu(list.map((f) => ({ label: f.rel.split('/').pop()!, checked: f.rel === props.rel, run: () => void openFile(f.rel) })), e.currentTarget);
              }}
            >
              {p}
            </button>
          </>
        )}
      </For>
      <Show when={section()}>
        <span class="s">/</span>
        <button class="crumb" onClick={(e) => openMenu(sections().map((s) => ({ label: s.title, checked: s.line === section()!.line, run: () => void openFile(s.rel, { line: s.line }) })), e.currentTarget)}>
          {section()!.title}
        </button>
      </Show>
      <Show when={env()}>
        <span class="s">/</span>
        <span>{env()}</span>
      </Show>
    </div>
  );
}
