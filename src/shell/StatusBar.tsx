// SPDX-License-Identifier: GPL-3.0-or-later
// Barre d'état (UX 3.9, ED-15, CMP-16, CMP-17, AI-01) : cellules boutons séparées par des filets 1 px.
import { For, Match, Show, Switch } from 'solid-js';
import { Icon } from '../components/Icon';
import { openMenu } from '../components/Menu';
import { STATUS_CELLS, type CellId } from './statusCells';
import { compile as cstate, isCompiling } from '../state/compile';
import { project, rootRel, chooseRoot } from '../state/project';
import { activeMeta, activeRel, cursor, editors, reloadFromDisk, setMeta } from '../state/editors';
import { S, setSetting } from '../state/settings';
import { ai, cancelPull, currentModel, startServer, refreshStatus, chatModels, selectModel } from '../state/assistant';
import { notifications, toggleCenter, unreadCount } from '../state/notifications';
import { layout, showBottom, winW } from '../state/layout';
import { pendingChord } from '../keyboard/dispatcher';
import { comboLabel } from '../keyboard/labels';
import { runCommand } from '../palette/commandRegistry';
import { autoModeEffective } from '../commands/compile';
import { recipeLabel, openRecipeMenu } from './TitleBar';
import { fmtBytes, fmtDuration, plural, basename } from '../util/text';
import * as ipc from '../ipc/commands';
import type { TextEncoding } from '../ipc/types';
import { reduceMotion } from '../commands/view';
import { openLink } from '../util/links';

function CompileCell() {
  return (
    <button class="cell strong" title="Ouvrir le journal" onClick={() => showBottom('log')}>
      <Switch fallback={<><span class="g g-idle" />Pas encore compilé</>}>
        <Match when={isCompiling()}>
          <Show when={!reduceMotion()} fallback={<span class="spin-text">...</span>}><span class="spin" /></Show>
          {cstate.installing ? `MiKTeX installe ${cstate.installing}...` : cstate.waitingQuiet ? 'Compilation en attente (écritures en cours)' : cstate.progress?.pass && cstate.progress.pass > 1 ? `Compilation (${recipeLabel(cstate.running?.recipe).split(', ').pop()}, passe ${cstate.progress.pass})` : 'Compilation...'}
        </Match>
        <Match when={cstate.last?.status === 'success'}>
          <span class="g g-ok" />Compilé en {fmtDuration(cstate.last!.durationMs)}
        </Match>
        <Match when={cstate.last?.status === 'failure'}>
          <span class="g g-err" />Échec, {plural(cstate.last!.counts.errors, 'erreur')}
        </Match>
        <Match when={cstate.last?.status === 'stalled'}>
          <span class="g g-warn" />Compilation bloquée
        </Match>
        <Match when={cstate.last?.status === 'cancelled'}>
          <span class="g g-idle" />Compilation annulée
        </Match>
        <Match when={cstate.last?.status === 'spawnError'}>
          <span class="g g-err" />Lancement impossible
        </Match>
      </Switch>
    </button>
  );
}

function diagText() {
  const c = cstate.counts;
  const parts: string[] = [];
  parts.push(c.errors ? plural(c.errors, 'erreur') : '0 erreur');
  if (c.warnings) parts.push(plural(c.warnings, 'avertissement'));
  if (c.badBoxes) parts.push(plural(c.badBoxes, 'bad box', 'bad boxes'));
  return parts.join(', ');
}

function OllamaCell() {
  const st = () => ai.status;
  const pull = () => Object.values(ai.pulls)[0];
  const loadedModel = () => st()?.loaded[0];
  return (
    <button
      class="cell"
      classList={{ strong: st()?.state === 'online' }}
      title={st() ? `Ollama ${st()!.version ?? ''}, ${st()!.host.replace(/^https?:\/\//, '')}${loadedModel() ? `, ${fmtBytes(loadedModel()!.sizeVramBytes)} en VRAM` : ''}` : 'Ollama'}
      onClick={(e) => {
        const s = st();
        const items = [];
        if (s?.state === 'online') {
          items.push({ header: true, label: 'Modèles chargés' });
          if (s.loaded.length) for (const l of s.loaded) items.push({ label: l.name, detail: `${fmtBytes(l.sizeVramBytes)} en VRAM`, disabled: true });
          else items.push({ label: 'Aucun modèle en mémoire', disabled: true });
          items.push({ separator: true }, { header: true, label: 'Modèle de chat' });
          for (const m of chatModels()) items.push({ label: m.name, checked: m.name === currentModel(), run: () => selectModel(m.name) });
        } else if (s?.state === 'offline') items.push({ label: 'Démarrer ollama serve', run: () => void startServer() });
        else if (s?.state === 'notInstalled') items.push({ label: 'Installer Ollama', run: () => openLink('https://ollama.com/download') });
        items.push({ separator: true }, { label: 'Vérifier maintenant', run: () => void refreshStatus(true) }, { label: 'Réglages de l\'IA locale', run: () => runCommand('app.settings') });
        if (pull()) items.push({ separator: true }, { label: `Annuler le téléchargement de ${pull()!.model}`, run: () => cancelPull(pull()!.pullId) });
        openMenu(items as any, e.currentTarget, { minWidth: 260 });
      }}
    >
      <Switch>
        <Match when={!S('ai.enabled')}><span class="g g-idle" />IA désactivée</Match>
        <Match when={pull()}>
          <span class="pull-bar" style={{ '--p': `${Math.round(((pull()!.completedBytes ?? 0) / (pull()!.totalBytes || 1)) * 100)}%` }} />
          {pull()!.model} : {Math.round(((pull()!.completedBytes ?? 0) / (pull()!.totalBytes || 1)) * 100)} %
        </Match>
        <Match when={ai.turns.some((t) => t.loadingModel)}><span class="spin" />Chargement du modèle</Match>
        <Match when={st()?.state === 'online'}><span class="g g-live" />Ollama {currentModel() ?? ''}</Match>
        <Match when={st()?.state === 'starting'}><span class="spin" />Démarrage d'Ollama</Match>
        <Match when={st()?.state === 'notInstalled'}><span class="g g-idle" />Ollama absent</Match>
        <Match when={true}><span class="g g-idle" /><span style={{ color: 'var(--fg-3)' }}>Ollama hors ligne</span></Match>
      </Switch>
    </button>
  );
}

const ENCODINGS: TextEncoding[] = ['utf-8', 'utf-8-bom', 'windows-1252', 'iso-8859-1', 'utf-16le'];
const ENC_LABEL: Record<TextEncoding, string> = { 'utf-8': 'UTF-8', 'utf-8-bom': 'UTF-8 avec BOM', 'windows-1252': 'Windows-1252', 'iso-8859-1': 'ISO-8859-1', 'utf-16le': 'UTF-16 LE' };

async function reopenWithEncoding(rel: string, encoding: TextEncoding) {
  const m = editors.meta[rel];
  if (m?.dirty) {
    const { confirmDialog } = await import('../components/Dialog');
    if (!(await confirmDialog('Rouvrir avec un autre encodage', 'Les modifications non enregistrées seront perdues.', 'Rouvrir'))) return;
  }
  try {
    await ipc.fsReadFile({ rel, encoding });
    setMeta(rel, 'encoding', encoding);
    await reloadFromDisk(rel);
  } catch (e) {
    const { notify } = await import('../state/notifications');
    notify('error', (e as { message: string }).message);
  }
}

function Cell(props: { id: CellId }) {
  const meta = () => activeMeta();
  const rel = () => activeRel();
  return (
    <Switch>
      <Match when={props.id === 'compile'}><CompileCell /></Match>
      <Match when={props.id === 'recipe' && project.info}>
        <button class="cell" title={project.info!.root.recipeFromMagic ? 'Recette imposée par un commentaire magique % !TeX program' : 'Recette de compilation'} onClick={(e) => openRecipeMenu(e.currentTarget)}>
          <Show when={project.info!.root.recipeFromMagic}><span class="magic">!</span></Show>
          {recipeLabel(project.info!.root.recipe)}
        </button>
      </Match>
      <Match when={props.id === 'root' && project.info}>
        <button
          class="cell"
          title={`Racine : ${rootReasonLabel()}`}
          onClick={(e) => openMenu([
            ...(project.info!.root.candidates.length ? project.info!.root.candidates : [rootRel() ?? '']).filter(Boolean).map((c) => ({ label: c, checked: c === rootRel(), run: () => void chooseRoot(c) })),
            { separator: true },
            { label: 'Définir le fichier actif comme racine', disabled: !rel()?.endsWith('.tex'), run: () => void chooseRoot(rel()) },
            { label: 'Détection automatique', checked: project.info!.root.reason !== 'explicit', run: () => void chooseRoot(null) },
          ], e.currentTarget, { minWidth: 260 })}
        >
          <Show when={project.info!.root.reason === 'magicComment'}><span class="magic" title="Commentaire magique % !TeX root">!</span></Show>
          {rootRel() ? `Racine : ${basename(rootRel()!)}` : 'Aucune racine'}
        </button>
      </Match>
      <Match when={props.id === 'diagnostics' && project.info}>
        <button class="cell" title="Ouvrir Problèmes" onClick={() => showBottom('problems')}>
          <Show when={cstate.counts.errors} fallback={<Show when={cstate.counts.warnings || cstate.counts.badBoxes}><span class="g g-warn" /></Show>}><span class="g g-err" /></Show>
          {diagText()}
        </button>
      </Match>
      <Match when={props.id === 'auto' && project.info && winW() >= 1366}>
        <button class="cell" title="Basculer la compilation automatique" onClick={() => runCommand('compile.toggleAuto')}>
          {autoModeEffective() === 'onSave' ? "Auto à l'enregistrement" : autoModeEffective() === 'idle' ? 'Auto après pause de frappe' : 'Compilation manuelle'}
        </button>
      </Match>
      <Match when={props.id === 'chord' && pendingChord()}>
        <span class="cell strong chord">{comboLabel(pendingChord()!)}, en attente de la seconde touche...</span>
      </Match>
      <Match when={props.id === 'transient' && notifications.transient}>
        <span class="cell transient" role="status">{notifications.transient}</span>
      </Match>
      <Match when={props.id === 'cursor' && rel()}>
        <button class="cell" title="Aller à la ligne" onClick={() => runCommand('edit.gotoLine')}>
          Ln {cursor().line}, Col {cursor().col}
          <Show when={cursor().selChars}> ({cursor().selChars} sélectionnés)</Show>
        </button>
      </Match>
      <Match when={props.id === 'indent' && rel() && winW() >= 1366}>
        <button class="cell" title="Indentation" onClick={(e) => openMenu([
          ...[2, 4, 8].map((n) => ({ label: `Espaces : ${n}`, checked: S('editor.insertSpaces') && S('editor.tabSize') === n, run: () => void import('../state/settings').then((m) => m.setSettings({ 'editor.insertSpaces': true, 'editor.tabSize': n })) })),
          { label: 'Tabulations', checked: !S('editor.insertSpaces'), run: () => void setSetting('editor.insertSpaces', false) },
        ], e.currentTarget)}>
          {S('editor.insertSpaces') ? `Espaces : ${S('editor.tabSize')}` : `Tabulations : ${S('editor.tabSize')}`}
        </button>
      </Match>
      <Match when={props.id === 'encoding' && meta()}>
        <button class="cell" title={project.info?.root.magic.encoding ? `Encodage déclaré : % !TeX encoding = ${project.info.root.magic.encoding}` : 'Rouvrir avec un autre encodage'}
          onClick={(e) => openMenu([{ header: true, label: 'Rouvrir avec l\'encodage' }, ...ENCODINGS.map((enc) => ({ label: ENC_LABEL[enc], checked: meta()!.encoding === enc, run: () => void reopenWithEncoding(rel()!, enc) }))], e.currentTarget)}>
          {ENC_LABEL[meta()!.encoding]}
        </button>
      </Match>
      <Match when={props.id === 'eol' && meta() && winW() >= 1366}>
        <button class="cell" title="Fin de ligne (clic : convertir)" onClick={(e) => openMenu((['lf', 'crlf'] as const).map((x) => ({
          label: x.toUpperCase(), checked: meta()!.eol === x,
          run: () => { if (meta()!.eol !== x) { setMeta(rel()!, 'eol', x); setMeta(rel()!, 'dirty', true); } },
        })), e.currentTarget)}>
          {meta()!.eol.toUpperCase()}{meta()!.mixedEol ? ' (mixte)' : ''}
        </button>
      </Match>
      <Match when={props.id === 'lang' && rel() && winW() >= 1440}>
        <button class="cell" title="Langue de vérification (v1)" disabled>{project.info?.root.magic.spellcheck ?? 'fr_FR'}</button>
      </Match>
      <Match when={props.id === 'ollama'}><OllamaCell /></Match>
      <Match when={props.id === 'bell'}>
        <button class="cell" title="Notifications" onClick={() => toggleCenter()}>
          <Icon name="bell" size={13} />
          <Show when={unreadCount()}><span class="cnt">{unreadCount()}</span></Show>
        </button>
      </Match>
    </Switch>
  );
}

function rootReasonLabel(): string {
  const r = project.info?.root.reason;
  return ({
    explicit: 'choisie explicitement', magicComment: 'commentaire % !TeX root', includesActive: 'inclut le fichier actif',
    subfiles: 'classe subfiles', activeHasDocumentclass: 'fichier actif avec \\documentclass', nameHeuristic: 'nom du fichier',
    singleCandidate: 'seul candidat', ambiguous: 'plusieurs candidats', none: 'aucune',
  } as Record<string, string>)[r ?? 'none'] ?? '';
}

export function StatusBar() {
  const visible = (side: 'left' | 'right') =>
    STATUS_CELLS.filter((c) => c.side === side && c.lot === 'mvp' && (!layout.focus || c.focus));
  return (
    <footer class="status" role="status" data-zone="status">
      <For each={visible('left')}>{(c) => <Cell id={c.id} />}</For>
      <span class="grow" />
      <div class="r">
        <For each={visible('right')}>{(c) => <Cell id={c.id} />}</For>
      </div>
      <div class="sr-only" aria-live="polite">{cstate.announcement}</div>
    </footer>
  );
}
