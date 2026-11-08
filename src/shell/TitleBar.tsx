// SPDX-License-Identifier: GPL-3.0-or-later
// Barre de titre HTML (UX 3.2, WIN-01 à WIN-03, UI-10) : marque, menus textuels avec lettres d'accès (Alt),
// centre de commande, groupe de compilation, disposition et thème, boutons de fenêtre 46 x 32 px.
// Snap Layouts : tauri-plugin-snap-layout attaché au bouton #win-max (isolé ici, risque R2).
import { For, Show, createSignal, onCleanup, onMount } from 'solid-js';
import { Icon } from '../components/Icon';
import { closeMenu, menuOpen, openMenu } from '../components/Menu';
import { Toggle } from '../components/controls';
import { MENUS } from './menuModel';
import { app, openPalette } from '../state/app';
import { compile as cstate, isCompiling } from '../state/compile';
import { project, rootRel } from '../state/project';
import { activeRel } from '../state/editors';
import { S, setSetting } from '../state/settings';
import { layout, PRESET_LABELS, applyPreset, isCompactWidth, type Preset } from '../state/layout';
import { resolve, titleWithKey, shortcutFor } from '../keyboard/dispatcher';
import { comboOf } from '../keyboard/keymap';
import { activeScopes } from '../keyboard/scopes';
import { runCommand } from '../palette/commandRegistry';
import { backend } from '../ipc/transport';
import { cancelCompile, compile, autoModeEffective } from '../commands/compile';
import { toggleTheme } from '../commands/view';
import { basename } from '../util/text';
import type { RecipeId } from '../ipc/types';

export function recipeLabel(id: RecipeId | undefined | null): string {
  const r = cstate.recipes.find((x) => x.id === id);
  if (r) return r.label;
  return ({ latexmkPdf: 'latexmk, pdfLaTeX', latexmkXe: 'latexmk, XeLaTeX', latexmkLua: 'latexmk, LuaLaTeX', directPdf: 'pdfLaTeX direct', directXe: 'XeLaTeX direct', directLua: 'LuaLaTeX direct', tectonic: 'Tectonic, XeTeX' } as Record<string, string>)[id ?? ''] ?? 'latexmk, pdfLaTeX';
}

export function openRecipeMenu(anchor: HTMLElement): void {
  const fromMagic = project.info?.root.recipeFromMagic;
  const items = cstate.recipes.map((r) => ({
    label: r.label,
    detail: r.available ? undefined : r.unavailableReason ?? 'Indisponible',
    checked: r.id === (project.info?.root.recipe ?? S('compile.recipe')),
    disabled: r.available ? false : (r.unavailableReason ?? 'Indisponible'),
    run: () => void setSetting('compile.recipe', r.id),
  }));
  if (fromMagic) items.unshift({ label: `Imposée par % !TeX program = ${project.info?.root.magic.programRaw}`, detail: undefined, checked: false, disabled: 'Commentaire magique', run: () => undefined });
  openMenu(items, anchor, { minWidth: 260 });
}

export function TitleBar() {
  const [maximized, setMaximized] = createSignal(true);
  const [altActive, setAltActive] = createSignal(false);
  let menusEl!: HTMLElement;

  onMount(async () => {
    const b = await backend();
    setMaximized(await b.window.isMaximized().catch(() => true));
    const un = await b.window.onResized(async () => setMaximized(await b.window.isMaximized().catch(() => true)));
    onCleanup(un);
    if (b.kind === 'tauri' && !S('window.nativeTitleBar')) {
      try {
        const snap = await import('tauri-plugin-snap-layout');
        snap.attach('win-max');
        onCleanup(() => void snap.detach());
      } catch {
        /* Windows 10 ou plugin absent : aucune erreur (WIN-02) */
      }
    }
  });

  // Alt seul : lettres d'accès ; Alt+lettre : ouvre le menu (UI-10)
  let altDown = false;
  let altUsed = false;
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Alt' && !e.ctrlKey) {
      altDown = true;
      altUsed = false;
      return;
    }
    if (altDown) altUsed = true;
    if (e.altKey && !e.ctrlKey && !e.shiftKey && e.key.length === 1 && !isCompactWidth()) {
      const m = MENUS.findIndex((x) => x.access.toLowerCase() === e.key.toLowerCase() || stripAccents(x.access) === stripAccents(e.key));
      // Alt+lettre n'ouvre un menu que si aucune commande n'utilise cette combinaison (Alt+K, Alt+Y...)
      if (m >= 0 && !shortcutTaken(e)) {
        e.preventDefault();
        e.stopPropagation();
        openTop(m);
      }
    }
  };
  const onKeyUp = (e: KeyboardEvent) => {
    if (e.key === 'Alt' && altDown && !altUsed) {
      e.preventDefault();
      if (altActive()) setAltActive(false);
      else {
        setAltActive(true);
        (menusEl.querySelector('button') as HTMLElement | null)?.focus();
      }
    }
    if (e.key === 'Alt') altDown = false;
  };
  const onBlur = () => setAltActive(false);
  onMount(() => {
    window.addEventListener('keydown', onKeyDown, { capture: true });
    window.addEventListener('keyup', onKeyUp, { capture: true });
    window.addEventListener('mousedown', onBlur);
  });
  onCleanup(() => {
    window.removeEventListener('keydown', onKeyDown, { capture: true });
    window.removeEventListener('keyup', onKeyUp, { capture: true });
    window.removeEventListener('mousedown', onBlur);
  });

  const openTop = (i: number) => {
    const btn = menusEl.querySelectorAll<HTMLElement>('.menus > button')[i];
    if (!btn) return;
    setAltActive(true);
    openMenu(MENUS[i].items(), btn, { minWidth: 260, onClose: () => setAltActive(false) });
  };
  const hoverOpen = (i: number) => {
    if (menuOpen()) openTop(i);
  };

  const win = async (a: 'min' | 'max' | 'close') => {
    const b = await backend();
    if (a === 'min') await b.window.minimize();
    if (a === 'max') { await b.window.toggleMaximize(); setMaximized(await b.window.isMaximized()); }
    if (a === 'close') await runCommand('app.quit');
  };
  const dragDown = async (e: MouseEvent) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest('button, input')) return;
    if (e.detail === 2) return void win('max');
    const b = await backend();
    void b.window.startDragging();
  };

  const center = () => {
    if (app.screen === 'onboarding') return 'Bienvenue dans Cartouche';
    if (!project.info) return null;
    return null;
  };
  const native = () => S('window.nativeTitleBar');

  return (
    <header class="titlebar" classList={{ native: native() }} data-tauri-drag-region onMouseDown={dragDown} data-zone="titlebar">
      <Show when={!native()}>
        <button
          class="brand"
          title="Cartouche (menu de la fenêtre)"
          onClick={(e) => openMenu([
            { label: 'Restaurer', disabled: !maximized(), run: () => void win('max') },
            { label: 'Réduire', run: () => void win('min') },
            { label: 'Agrandir', disabled: maximized(), run: () => void win('max') },
            { separator: true },
            { label: 'Fermer', hint: 'Alt+F4', run: () => void win('close') },
          ], e.currentTarget)}
        >
          <Icon name="brand" size={18} />
        </button>
      </Show>
      <Show when={app.screen === 'project' || app.screen === 'welcome'}>
        <nav class="menus" classList={{ alt: altActive() }} aria-label="Menus" ref={menusEl} role="menubar">
          <For each={MENUS}>
            {(m, i) => (
              <button role="menuitem" onClick={() => (menuOpen() ? closeMenu() : openTop(i()))} onMouseEnter={() => hoverOpen(i())}
                onKeyDown={(e) => {
                  if (e.key === 'ArrowRight') (menusEl.querySelectorAll<HTMLElement>('.menus > button')[(i() + 1) % MENUS.length])?.focus();
                  if (e.key === 'ArrowLeft') (menusEl.querySelectorAll<HTMLElement>('.menus > button')[(i() + MENUS.length - 1) % MENUS.length])?.focus();
                  if (e.key === 'ArrowDown' || e.key === 'Enter') { e.preventDefault(); openTop(i()); }
                  if (e.key === 'Escape') { setAltActive(false); (document.activeElement as HTMLElement)?.blur(); }
                }}
              >
                {accessLabel(m.label, m.access)}
              </button>
            )}
          </For>
        </nav>
        <button class="menu-collapsed" aria-label="Menu" onClick={(e) => openMenu(MENUS.map((m) => ({ label: m.label, submenu: m.items() })), e.currentTarget)}>
          <Icon name="menu" />
        </button>
      </Show>
      <div class="command" data-tauri-drag-region>
        <button title={`Palette de commandes (${shortcutFor('palette.commands') ?? 'Ctrl+Shift+P'})`} onClick={() => openPalette('commands')}>
          <Icon name="search" size={13} style={{ color: 'var(--fg-3)' }} />
          <Show when={project.info} fallback={<span>{center() ?? 'Cartouche'}</span>}>
            <span class="proj">{project.info!.name}</span>
            <span style={{ color: 'var(--fg-3)' }}>/</span>
            <span>{activeRel() && !activeRel()!.startsWith('@') ? basename(rootRel() ?? activeRel()!) : basename(rootRel() ?? '')}</span>
          </Show>
          <span class="hint">Commande ou fichier <kbd>{shortcutFor('palette.quickOpen')}</kbd></span>
        </button>
      </div>
      <Show when={app.screen === 'project'}>
        <div class="compile">
          <Show
            when={isCompiling()}
            fallback={
              <button class="btn primary" title={titleWithKey('Compiler et afficher', 'compile.build')} onClick={() => void compile()} disabled={!rootRel()}>
                <Icon name="play" />Compiler<kbd>{shortcutFor('compile.build')}</kbd>
              </button>
            }
          >
            <button class="btn primary stop" title={titleWithKey('Arrêter la compilation', 'compile.cancel')} onClick={() => void cancelCompile()}>
              <span class="stop-sq" />Arrêter<kbd>{shortcutFor('compile.cancel')}</kbd>
            </button>
          </Show>
          <button class="btn select opt-1" title="Recette de compilation" onClick={(e) => openRecipeMenu(e.currentTarget)}>
            <Show when={project.info?.root.recipeFromMagic}><span class="magic" title="Commentaire magique % !TeX program">!</span></Show>
            {recipeLabel(project.info?.root.recipe ?? S('compile.recipe'))}
            <Icon name="chev" />
          </button>
          <Toggle
            on={autoModeEffective() !== 'off'}
            label="Auto"
            title={autoModeEffective() === 'idle' ? 'Compilation automatique après une pause de frappe' : "Compilation automatique à l'enregistrement"}
            onChange={(v) => void setSetting('compile.autoMode', v ? 'onSave' : 'off')}
          />
          <Show when={isCompiling()}><span class="compile-progress" aria-hidden="true" /></Show>
        </div>
        <div class="tools">
          <button
            class="ibtn"
            title={`Disposition : ${PRESET_LABELS[layout.preset]}`}
            onClick={(e) => openMenu((Object.keys(PRESET_LABELS) as Preset[]).map((p) => ({ label: PRESET_LABELS[p], checked: layout.preset === p, run: () => applyPreset(p) })).concat([{ separator: true } as any, { label: 'Mode focus', checked: layout.focus, hint: shortcutFor('view.focusMode'), run: () => runCommand('view.focusMode') } as any]), e.currentTarget)}
          >
            <Icon name="layout" />
          </button>
          <button class="ibtn" title="Basculer thème clair / sombre" onClick={toggleTheme}><Icon name="theme" /></button>
        </div>
      </Show>
      <Show when={!native()}>
        <div class="winctl">
          <button aria-label="Réduire" onClick={() => void win('min')}><svg viewBox="0 0 10 10"><path d="M0 5.5h10" /></svg></button>
          <button id="win-max" aria-label={maximized() ? 'Restaurer' : 'Agrandir'} onClick={() => void win('max')}>
            <Show when={maximized()} fallback={<svg viewBox="0 0 10 10"><path d="M.5 .5h9v9h-9z" /></svg>}>
              <svg viewBox="0 0 10 10"><path d="M2.5 .5h7v7M.5 2.5h7v7h-7z" /></svg>
            </Show>
          </button>
          <button class="close" aria-label="Fermer" onClick={() => void win('close')}><svg viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10" /></svg></button>
        </div>
      </Show>
    </header>
  );
}

function stripAccents(s: string) {
  return s.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase();
}
function accessLabel(label: string, access: string) {
  const i = label.indexOf(access);
  const j = i >= 0 ? i : label.toLowerCase().indexOf(access.toLowerCase());
  if (j < 0) return label;
  return (<>{label.slice(0, j)}<u>{label[j]}</u>{label.slice(j + 1)}</>);
}
function shortcutTaken(e: KeyboardEvent): boolean {
  return !!resolve(comboOf(e), activeScopes(e.target as Element), e).binding;
}
