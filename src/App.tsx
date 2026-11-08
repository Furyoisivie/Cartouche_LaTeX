// SPDX-License-Identifier: GPL-3.0-or-later
// Grille de la fenêtre (UI-01 à UI-05) et montage paresseux des surfaces (UI-11) :
// barre de titre | barre d'activité, barre latérale, zone de travail (éditeur, dock droit, assistant en
// colonne), panneau bas sous l'éditeur et le dock seulement | barre d'état.
import { Match, Show, Switch, createEffect, createSignal, lazy, onMount, Suspense } from 'solid-js';
import { TitleBar } from './shell/TitleBar';
import { ActivityBar } from './shell/ActivityBar';
import { Sidebar } from './shell/Sidebar';
import { StatusBar } from './shell/StatusBar';
import { Splitter } from './shell/Splitter';
import { AmbiguousRootBanner, TrustBanner } from './shell/Banner';
import { EditorArea } from './editor/EditorView';
import { BottomPanel } from './bottom/BottomPanel';
import { MenuHost } from './components/Menu';
import { DialogHost } from './components/Dialog';
import { Toasts, NotificationCenter } from './notifications/Toasts';
import { Welcome } from './welcome/Welcome';
import { ChipPreviewHost } from './assistant/ContextChips';
import { app } from './state/app';
import { MIN, assistantMode, chatColumnVisible, layout, resetProportion, setDockTab, setLayout, winW } from './state/layout';
import { pdf } from './state/pdf';
import { isCompiling } from './state/compile';
import { scheduleWorkspaceSave } from './commands/file';
import { titleWithKey } from './keyboard/dispatcher';

const PdfPane = lazy(() => import('./pdf/PdfPane').then((m) => ({ default: m.PdfPane })));
const AssistantPanel = lazy(() => import('./assistant/AssistantPanel').then((m) => ({ default: m.AssistantPanel })));
const TerminalPanel = lazy(() => import('./terminal/TerminalPanel').then((m) => ({ default: m.TerminalPanel })));
const Onboarding = lazy(() => import('./onboarding/Onboarding'));
const Palette = lazy(() => import('./palette/Palette').then((m) => ({ default: m.Palette })));
const Metrics = lazy(() => import('./shell/Metrics'));

function Dock() {
  // Le volet PDF n'est monté (PDF.js chargé) qu'à la première demande : PDF présent, compilation ou onglet visible.
  const [pdfWanted, setPdfWanted] = createSignal(false);
  const [chatWanted, setChatWanted] = createSignal(false);
  const [termWanted, setTermWanted] = createSignal(false);
  createEffect(() => { if (!pdfWanted() && (pdf.doc || isCompiling())) setPdfWanted(true); });
  createEffect(() => { if (!chatWanted() && layout.dockTab === 'assistant') setChatWanted(true); });
  createEffect(() => { if (!termWanted() && layout.dockTab === 'terminal') setTermWanted(true); });
  const wantPdf = pdfWanted;
  const wantChat = chatWanted;
  const wantTerm = termWanted;
  const tabMode = () => assistantMode() === 'tab';
  return (
    <section class="dock" aria-label="Volet droit" classList={{ fullscreen: layout.pdfFullscreen }}>
      <div class="phead" role="tablist">
        <button class="dtab" classList={{ on: layout.dockTab === 'pdf' }} role="tab" aria-selected={layout.dockTab === 'pdf'} onClick={() => setDockTab('pdf')}>PDF</button>
        <Show when={tabMode()}>
          <button class="dtab" classList={{ on: layout.dockTab === 'assistant' }} role="tab" aria-selected={layout.dockTab === 'assistant'} title={titleWithKey('Assistant', 'ai.open')} onClick={() => setDockTab('assistant')}>Assistant</button>
        </Show>
        <Show when={layout.terminalInDock}>
          <button class="dtab" classList={{ on: layout.dockTab === 'terminal' }} role="tab" aria-selected={layout.dockTab === 'terminal'} onClick={() => setDockTab('terminal')}>Terminal</button>
        </Show>
        <span class="meta num">{pdf.doc ? `${pdf.doc.pdfAbs.split('\\').pop()}, compilé à ${new Date(pdf.doc.mtimeMs).toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' })}` : ''}</span>
      </div>
      <div class="dock-body">
        <div class="dock-view" data-zone="pdf" style={{ display: layout.dockTab === 'pdf' ? undefined : 'none' }}>
          <Show when={wantPdf() || app.env?.tex.kind === 'none'} fallback={<div class="nopdf"><div class="nopdf-page"><p>Pas encore de PDF. Compilez avec F5.</p></div></div>}>
            <Suspense><PdfPane /></Suspense>
          </Show>
        </div>
        <Show when={tabMode() && wantChat()}>
          <div class="dock-view" style={{ display: layout.dockTab === 'assistant' ? undefined : 'none' }}>
            <Suspense><AssistantPanel asTab /></Suspense>
          </div>
        </Show>
        <Show when={layout.terminalInDock && wantTerm()}>
          <div class="dock-view" data-zone="bottom" style={{ display: layout.dockTab === 'terminal' ? undefined : 'none' }}>
            <Suspense><TerminalPanel compact /></Suspense>
          </div>
        </Show>
      </div>
    </section>
  );
}

function Workspace() {
  let top!: HTMLDivElement;
  const [chatEverShown, setChatEverShown] = createSignal(false);
  const chatCol = chatColumnVisible;
  createEffect(() => { if (chatCol() && !chatEverShown()) setChatEverShown(true); });
  const sideW = () => (layout.sideOpen && !layout.focus ? layout.sideWidth : 0);
  const showSide = () => layout.sideOpen && !layout.focus && winW() >= 1100;
  const showBottom = () => layout.bottomOpen && !layout.focus;
  const editorFr = () => layout.editorFrac;
  const persist = () => scheduleWorkspaceSave();
  return (
    <div class="body" classList={{ focus: layout.focus }} style={{ 'grid-template-columns': `${layout.focus ? 0 : 'var(--w-activity)'} ${showSide() ? `${sideW()}px` : '0px'} minmax(0,1fr)` }}>
      <Show when={!layout.focus}><ActivityBar /></Show>
      <Show when={!layout.focus} fallback={<div />}>
        <div class="side-wrap" style={{ display: showSide() ? undefined : 'none' }}>
          <Sidebar />
          <Splitter dir="col" label="Redimensionner la barre latérale"
            onDrag={(d) => {
              const w = layout.sideWidth + d;
              if (w < MIN.side - 40) setLayout('sideOpen', false);
              else setLayout('sideWidth', Math.max(MIN.side, Math.min(480, w)));
            }}
            onReset={() => resetProportion('side')} onEnd={persist} />
        </div>
      </Show>
      <main class="work" style={{ 'grid-template-rows': showBottom() ? (layout.bottomMax ? '0px 1px minmax(0,1fr)' : `minmax(0,1fr) 1px ${layout.bottomHeight}px`) : 'minmax(0,1fr) 0 0' }}>
        <div class="top-wrap">
          <TrustBanner />
          <AmbiguousRootBanner />
          <div class="top" ref={top} style={{
            'grid-template-columns': `minmax(${MIN.editor}px, ${editorFr()}fr) 1px minmax(${MIN.pdf}px, ${1 - editorFr()}fr)${chatCol() ? ` 1px ${layout.chatWidth}px` : ''}`,
          }}>
            <EditorArea />
            <Splitter dir="col" label="Redimensionner l'éditeur et le PDF"
              onDrag={(d) => {
                const r = top.getBoundingClientRect();
                const avail = r.width - (chatCol() ? layout.chatWidth : 0);
                setLayout('editorFrac', Math.max(MIN.editor / avail, Math.min(1 - MIN.pdf / avail, layout.editorFrac + d / avail)));
              }}
              onReset={() => resetProportion('editor')} onEnd={persist} />
            <Dock />
            <Show when={chatCol()}>
              <Splitter dir="col" label="Redimensionner l'assistant"
                onDrag={(d) => setLayout('chatWidth', Math.max(MIN.chat, Math.min(560, layout.chatWidth - d)))}
                onReset={() => resetProportion('chat')} onEnd={persist} />
            </Show>
            <Show when={chatEverShown() && assistantMode() === 'column'}>
              <div class="chat-col" style={{ display: chatCol() ? undefined : 'none' }}>
                <Suspense><AssistantPanel /></Suspense>
              </div>
            </Show>
          </div>
        </div>
        <Splitter dir="row" label="Redimensionner le panneau bas"
          onDrag={(d) => {
            const h = layout.bottomHeight - d;
            if (h < MIN.bottom - 40) setLayout('bottomOpen', false);
            else setLayout({ bottomHeight: Math.max(MIN.bottom, Math.min(window.innerHeight - 200, h)), bottomMax: false });
          }}
          onReset={() => resetProportion('bottom')} onEnd={persist} />
        <Show when={showBottom()} fallback={<div />}><BottomPanel /></Show>
      </main>
    </div>
  );
}

export function App() {
  onMount(() => document.documentElement.classList.add('ready'));
  return (
    <div class="app" classList={{ 'no-title': layout.fullscreen }}>
      <Show when={!layout.fullscreen}><TitleBar /></Show>
      <Switch>
        <Match when={app.screen === 'loading'}><div class="body loading" /></Match>
        <Match when={app.screen === 'onboarding'}><Suspense><Onboarding /></Suspense></Match>
        <Match when={app.screen === 'welcome'}><Welcome /></Match>
        <Match when={app.screen === 'project'}><Workspace /></Match>
      </Switch>
      <Show when={app.screen !== 'onboarding'}><StatusBar /></Show>
      <Show when={app.palette.open}><Suspense><Palette /></Suspense></Show>
      <Show when={app.metricsOpen}><Suspense><Metrics /></Suspense></Show>
      <MenuHost />
      <DialogHost />
      <Toasts />
      <NotificationCenter />
      <ChipPreviewHost />
    </div>
  );
}
