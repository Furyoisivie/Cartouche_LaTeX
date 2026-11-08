// SPDX-License-Identifier: GPL-3.0-or-later
// Volet PDF (UX 3.6) : barre d'outils, règles, zone de rendu, états (pas de PDF, aucune distribution TeX,
// échec avec dernier PDF valide, compilation en cours).
import { Show, createEffect, createSignal, on, onCleanup, onMount } from 'solid-js';
import { Icon } from '../components/Icon';
import { EmptyState } from '../components/controls';
import { openMenu } from '../components/Menu';
import { compile as cstate, isCompiling } from '../state/compile';
import { FIT_LABEL, nextZoom, pdf, setPdf, setPdfController, type FitMode } from '../state/pdf';
import { S, setSetting } from '../state/settings';
import { app } from '../state/app';
import { notify, statusMessage } from '../state/notifications';
import { titleWithKey } from '../keyboard/dispatcher';
import { runCommand } from '../palette/commandRegistry';
import { compile, syncInverse } from '../commands/compile';
import { copyPdfPath, openExternalPdf } from '../commands/pdf';
import { effectiveTheme, reduceMotion } from '../commands/view';
import { Ruler, type RulerGeometry } from './Rulers';
import { formatCoords } from './coords';
import { Viewer, type Fit } from './Viewer';
import { openLink } from '../util/links';
import { fmtClock } from '../util/text';
import { mark } from '../util/perf';

export function PdfToolbar(props: { viewer: () => Viewer | null }) {
  const [pageInput, setPageInput] = createSignal('');
  const zoomLabel = () => (pdf.fit !== 'custom' && pdf.fit !== 'actual' ? FIT_LABEL[pdf.fit] : `${Math.round(pdf.zoom * 100)} %`);
  const fits: { f: FitMode; label: string; cmd: string }[] = [
    { f: 'actual', label: 'Taille réelle', cmd: 'pdf.fitActual' },
    { f: 'pageWidth', label: 'Largeur de page', cmd: 'pdf.fitWidth' },
    { f: 'textWidth', label: 'Largeur du texte', cmd: 'pdf.fitText' },
    { f: 'page', label: 'Page entière', cmd: 'pdf.fitPage' },
  ];
  return (
    <div class="ptools" role="toolbar" aria-label="Barre d'outils PDF">
      <input
        class="field page-in num"
        aria-label="Page courante"
        value={pageInput() || String(pdf.page)}
        onFocus={(e) => e.currentTarget.select()}
        onInput={(e) => setPageInput(e.currentTarget.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            const n = Number(pageInput());
            if (n >= 1) props.viewer()?.gotoPage(Math.min(n, pdf.pageCount));
            setPageInput('');
            e.currentTarget.blur();
          }
          if (e.key === 'Escape') { setPageInput(''); e.currentTarget.blur(); }
        }}
        onBlur={() => setPageInput('')}
        disabled={!pdf.doc}
      />
      <span class="of num">/ {pdf.pageCount || 0}</span>
      <button class="ibtn" title={titleWithKey('Zoom arrière', 'pdf.zoomOut')} disabled={!pdf.doc} onClick={() => props.viewer()?.setZoom(nextZoom(pdf.zoom, -1))}><Icon name="minus" /></button>
      <button
        class="field zoom"
        title="Ajustement et zoom"
        disabled={!pdf.doc}
        onClick={(e) => openMenu([
          ...fits.map((x) => ({ label: x.label, checked: pdf.fit === x.f, hint: titleWithKey('', x.cmd).replace(/^ \(|\)$/g, ''), run: () => void props.viewer()?.applyFit(x.f as Fit) })),
          { separator: true },
          ...[0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4].map((z) => ({ label: `${z * 100} %`, checked: pdf.fit === 'custom' && Math.abs(pdf.zoom - z) < 0.01, run: () => props.viewer()?.setZoom(z) })),
        ], e.currentTarget, { minWidth: 180 })}
      >
        {zoomLabel()}
      </button>
      <button class="ibtn" title={titleWithKey('Zoom avant', 'pdf.zoomIn')} disabled={!pdf.doc} onClick={() => props.viewer()?.setZoom(nextZoom(pdf.zoom, 1))}><Icon name="plus" /></button>
      <span class="vsep" />
      <button class="ibtn" classList={{ on: pdf.fit === 'textWidth' }} title={titleWithKey('Largeur du texte', 'pdf.fitText')} disabled={!pdf.doc} onClick={() => void props.viewer()?.applyFit('textWidth')}><Icon name="width" /></button>
      <button class="ibtn opt-narrow" classList={{ on: pdf.fit === 'pageWidth' }} title={titleWithKey('Largeur de page', 'pdf.fitWidth')} disabled={!pdf.doc} onClick={() => void props.viewer()?.applyFit('pageWidth')}><Icon name="pageWidth" /></button>
      <button class="ibtn opt-narrow" classList={{ on: pdf.fit === 'page' }} title={titleWithKey('Page entière', 'pdf.fitPage')} disabled={!pdf.doc} onClick={() => void props.viewer()?.applyFit('page')}><Icon name="page" /></button>
      <span class="vsep" />
      <button class="ibtn" classList={{ on: S('pdf.rulers') }} aria-pressed={S('pdf.rulers')} title="Règles graduées (cm)" onClick={() => void setSetting('pdf.rulers', !S('pdf.rulers'))}><Icon name="ruler" /></button>
      <button class="ibtn" classList={{ on: S('pdf.followCursor') }} aria-pressed={S('pdf.followCursor')} title="Suivre le curseur (SyncTeX)" onClick={() => runCommand('synctex.toggleFollow')}><Icon name="target" /></button>
      <span class="grow" />
      <button class="ibtn" title={titleWithKey('Rechercher dans le PDF', 'pdf.find')} disabled={!pdf.doc} onClick={() => runCommand('pdf.find')}><Icon name="search" /></button>
      <button
        class="ibtn"
        title="Plus"
        onClick={(e) => openMenu([
          { label: 'Ouvrir dans la visionneuse externe', run: () => void openExternalPdf(), disabled: !pdf.doc },
          { label: 'Copier le chemin du PDF', run: () => void copyPdfPath(), disabled: !pdf.doc },
          { separator: true },
          { label: 'Défilement continu', checked: S('pdf.scrollMode') === 'continuous', run: () => void setSetting('pdf.scrollMode', 'continuous') },
          { label: 'Page à page', checked: S('pdf.scrollMode') === 'page', run: () => void setSetting('pdf.scrollMode', 'page') },
          { separator: true },
          { label: 'SyncTeX inverse au Ctrl+clic', checked: S('pdf.inverseTrigger') === 'ctrlClick', run: () => void setSetting('pdf.inverseTrigger', 'ctrlClick') },
          { label: 'SyncTeX inverse au double-clic', checked: S('pdf.inverseTrigger') === 'doubleClick', run: () => void setSetting('pdf.inverseTrigger', 'doubleClick') },
          { separator: true },
          { label: 'Inverser le PDF en thème sombre (v1)', disabled: 'Disponible en v1' },
        ], e.currentTarget)}
      >
        <Icon name="more" />
      </button>
    </div>
  );
}

function PdfFind(props: { viewer: () => Viewer | null }) {
  let input!: HTMLInputElement;
  onMount(() => input.focus());
  return (
    <div class="pdf-find">
      <input
        id="pdf-find"
        ref={input}
        class="field-in"
        placeholder="Rechercher dans le PDF"
        value={pdf.findQuery}
        onInput={(e) => setPdf('findQuery', e.currentTarget.value)}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === 'Enter') void props.viewer()?.findText(pdf.findQuery, e.shiftKey ? -1 : 1);
          if (e.key === 'Escape') {
            props.viewer()?.clearFind();
            setPdf('findOpen', false);
            props.viewer()?.focus();
          }
        }}
      />
      <span class="find-count num">{pdf.findHits ? `${pdf.findIndex + 1} / ${pdf.findHits}` : pdf.findQuery ? 'Aucun résultat' : ''}</span>
      <button class="ibtn" title="Précédent (Maj+Entrée)" onClick={() => void props.viewer()?.findText(pdf.findQuery, -1)}><Icon name="up" size={14} /></button>
      <button class="ibtn" title="Suivant (Entrée)" onClick={() => void props.viewer()?.findText(pdf.findQuery, 1)}><Icon name="chev" size={14} /></button>
      <button class="ibtn" title="Fermer (Échap)" onClick={() => { props.viewer()?.clearFind(); setPdf('findOpen', false); }}><Icon name="x" size={14} /></button>
    </div>
  );
}

export function PdfPane() {
  let scroller!: HTMLDivElement;
  const [viewer, setViewer] = createSignal<Viewer | null>(null);
  const [geom, setGeom] = createSignal<RulerGeometry | null>(null);
  const [pointerMark, setPointerMark] = createSignal<{ x: number; y: number; page: number } | null>(null);
  const [shownBuild, setShownBuild] = createSignal<string | null>(null);

  const updateGeom = () => {
    const v = viewer();
    const pr = v?.pageRect();
    if (!v || !pr) return setGeom(null);
    const m = v.markerGeometry();
    const pm = pointerMark();
    const markX = m && m.page === pr.n ? m.x : pm && pm.page === pr.n ? pm.x : null;
    const markY = m && m.page === pr.n ? m.y : pm && pm.page === pr.n ? pm.y : null;
    const rot = pr.size.rotation % 180 !== 0;
    setGeom({
      left: pr.left, top: pr.top, scale: pr.scale,
      widthPt: rot ? pr.size.height : pr.size.width, heightPt: rot ? pr.size.width : pr.size.height, markX, markY,
    });
  };

  onMount(() => {
    const v = new Viewer(scroller, {
      maxDpr: () => S('pdf.maxDevicePixelRatio'),
      cachePages: () => S('pdf.bitmapCachePages'),
      scrollMode: () => S('pdf.scrollMode'),
      reduceMotion,
      markerMs: () => S('synctex.markerMs'),
      inverseTrigger: () => S('pdf.inverseTrigger'),
      onPage: (page, count) => setPdf({ page, pageCount: count }),
      onZoom: (zoom, fit) => setPdf({ zoom, fit }),
      onGeometry: () => {
        v.setPointerPage(v.currentPage());
        updateGeom();
      },
      onInverse: (page, x, y, w) => {
        const id = v.buildId;
        if (id) void syncInverse(id, page, x, y, w);
      },
      onCopyCoords: (page, x, y) => {
        const t = formatCoords(x, y);
        void navigator.clipboard?.writeText(t).catch(() => undefined);
        setPointerMark({ x, y, page });
        updateGeom();
        statusMessage(`Copié : ${t} (page ${page})`);
      },
      onExternalLink: (url) => void openLink(url),
      onLoaded: (count, buildId) => {
        setPdf({ pageCount: count, loading: false, error: null });
        setShownBuild(buildId);
        mark(`pdfPainted:${buildId}`);
        updateGeom();
      },
      onError: (m) => {
        setPdf({ loading: false, error: m });
        notify('error', m);
      },
      onFindResult: (hits, index) => setPdf({ findHits: hits, findIndex: index }),
    });
    setViewer(v);
    setPdfController({
      showRects: (rects, label, opts) => v.showRects(rects, label, !!opts?.silent),
      gotoPage: (n) => v.gotoPage(n, true),
      setZoom: (z) => v.setZoom(z),
      setFit: (f) => void v.applyFit(f as Fit),
      focus: () => v.focus(),
      find: (q, dir) => void v.findText(q, dir),
    });
    onCleanup(() => {
      setPdfController(null);
      v.destroy();
    });
  });

  // Chargement du document courant (double tampon dans le Viewer)
  createEffect(on(() => pdf.doc?.buildId, (id) => {
    const v = viewer();
    const d = pdf.doc;
    if (!v || !d || !id || id === shownBuild()) return;
    setPdf('loading', true);
    void v.load(d.url, d.buildId, { initialZoom: pdf.zoom, initialFit: pdf.fit === 'custom' ? 'custom' : pdf.fit, initialPage: pdf.page });
  }));
  createEffect(on(() => [S('pdf.maxDevicePixelRatio'), S('pdf.scrollMode')], () => viewer()?.rerender(), { defer: true }));

  const failed = () => cstate.last && (cstate.last.status === 'failure' || cstate.last.status === 'stalled') && !isCompiling();
  const staleBanner = () => {
    if (!pdf.doc) return null;
    if (failed() && cstate.lastSuccessPdf?.buildId === pdf.doc.buildId) {
      return `Échec de compilation. Aperçu de la dernière compilation réussie (${fmtClock(cstate.lastSuccessAtMs ?? pdf.doc.mtimeMs)}).`;
    }
    if (failed()) return `Échec de compilation. Aperçu de la dernière compilation réussie (${fmtClock(pdf.doc.mtimeMs)}).`;
    if (pdf.doc.stale && !cstate.last) return `PDF plus ancien que les sources (${fmtClock(pdf.doc.mtimeMs)}). Compilez avec F5 pour le mettre à jour.`;
    return null;
  };
  const noTex = () => app.env?.tex.kind === 'none' || cstate.last?.status === 'spawnError';

  return (
    <div class="pdfpane" classList={{ 'no-rulers': !S('pdf.rulers') }}>
      <PdfToolbar viewer={viewer} />
      <Show when={isCompiling()}><div class="busy-band" aria-hidden="true" /></Show>
      <Show when={staleBanner()}>
        <div class="stale-banner" role="status"><span class="bar" /><span class={`g ${failed() ? 'g-err' : 'g-warn'}`} />{staleBanner()}</div>
      </Show>
      <Show when={pdf.findOpen}><PdfFind viewer={viewer} /></Show>
      <div class="viewer">
        <div class="corner" />
        <Ruler orient="h" geometry={geom()} themeKey={effectiveTheme()} />
        <Ruler orient="v" geometry={geom() ? { ...geom()!, left: geom()!.left } : null} themeKey={effectiveTheme()} />
        <div class="pages" ref={scroller} tabIndex={0} data-scope="pdf" aria-label="Pages du PDF" data-focus-target>
          <Show when={!pdf.doc}>
            <Show
              when={noTex()}
              fallback={
                <div class="nopdf">
                  <div class="nopdf-page">
                    <p>Pas encore de PDF. Compilez avec F5.</p>
                    <button class="btn primary" disabled={isCompiling()} onClick={() => void compile()}><Icon name="play" />Compiler<kbd>F5</kbd></button>
                  </div>
                </div>
              }
            >
              <NoTexState />
            </Show>
          </Show>
        </div>
      </div>
    </div>
  );
}

export function NoTexState() {
  return (
    <div class="notex" role="status">
      <span class="bar" />
      <div>
        <p class="notex-t">Aucune distribution TeX trouvée. Installez MiKTeX ou TeX Live, ou utilisez Tectonic (XeTeX uniquement, environ 20 Mo).</p>
        <div class="empty-a">
          <button class="btn primary" onClick={() => runCommand('help.checkEnv')}>Utiliser Tectonic</button>
          <button class="btn" onClick={() => void openLink('https://miktex.org/download')}>Installer MiKTeX</button>
          <button class="btn" onClick={() => void openLink('https://tug.org/texlive/windows.html')}>Installer TeX Live</button>
          <button class="btn ghost" onClick={() => import('../state/editors').then((m) => m.openSpecialTab(m.SETTINGS_TAB))}>Indiquer un chemin</button>
        </div>
      </div>
    </div>
  );
}

export { openLink } from '../util/links';
void EmptyState;
