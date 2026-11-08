// SPDX-License-Identifier: GPL-3.0-or-later
// Rendu Markdown incrémental par paragraphe terminé (AI-11) : seuls les blocs complets sont rendus par
// markdown-it (html: false, linkify: true) ; la fin en cours d'écriture reste en texte brut.
// markdown-it est chargé dynamiquement au premier affichage de l'assistant.

export interface Segment {
  kind: 'md' | 'code';
  /** Texte source du segment */
  text: string;
  lang?: string;
  /** Segment terminé (le rendu ne changera plus) */
  done: boolean;
}

/** Découpe le texte reçu en segments : paragraphes Markdown et blocs de code clôturés. */
export function segment(text: string, streaming: boolean): Segment[] {
  const out: Segment[] = [];
  const lines = text.split('\n');
  let buf: string[] = [];
  let inCode = false;
  let lang = '';
  const flushMd = (done: boolean) => {
    const t = buf.join('\n');
    if (t.trim()) {
      // Paragraphes séparés par une ligne vide : chacun est un segment
      const paras = t.split(/\n{2,}/);
      paras.forEach((p, i) => {
        if (p.trim()) out.push({ kind: 'md', text: p, done: done || i < paras.length - 1 });
      });
    }
    buf = [];
  };
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i];
    const fence = l.match(/^\s*```\s*([\w+-]*)\s*$/);
    if (!inCode && fence) {
      flushMd(true);
      inCode = true;
      lang = fence[1] || '';
      continue;
    }
    if (inCode && /^\s*```\s*$/.test(l)) {
      out.push({ kind: 'code', text: buf.join('\n'), lang, done: true });
      buf = [];
      inCode = false;
      continue;
    }
    buf.push(l);
  }
  if (inCode) out.push({ kind: 'code', text: buf.join('\n'), lang, done: !streaming });
  else flushMd(!streaming);
  return out;
}

type MdIt = { render(src: string): string };
let md: MdIt | null = null;
let loading: Promise<MdIt> | null = null;
export function loadMarkdown(): Promise<MdIt> {
  if (md) return Promise.resolve(md);
  if (!loading) {
    loading = import('markdown-it').then((m) => {
      const MarkdownIt = (m as any).default ?? m;
      const inst = new MarkdownIt({ html: false, linkify: true, breaks: false, typographer: false });
      // Liens : jamais d'ouverture directe ; interceptés par le composant (confirmation).
      md = inst;
      return inst;
    });
  }
  return loading;
}
export function renderMarkdown(src: string): string | null {
  return md ? md.render(src) : null;
}
const cache = new Map<string, string>();
/** Rendu mis en cache par texte source (un paragraphe terminé n'est rendu qu'une fois). */
export function renderCached(src: string): string | null {
  const c = cache.get(src);
  if (c !== undefined) return c;
  const r = renderMarkdown(src);
  if (r !== null) {
    cache.set(src, r);
    if (cache.size > 2000) cache.delete(cache.keys().next().value!);
  }
  return r;
}
