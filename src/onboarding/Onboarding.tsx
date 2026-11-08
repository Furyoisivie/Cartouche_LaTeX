// SPDX-License-Identifier: GPL-3.0-or-later
// Premier lancement (ONB-01 à ONB-03, planche 2) : 4 étapes (Environnement, Raccourcis, IA locale, Apparence),
// colonne d'étapes, Passer / Continuer / Tout passer ; lignes d'environnement au fil de env://item.
// Chargé dynamiquement (UI-11).
import { For, Match, Show, Switch, createSignal, onCleanup, onMount } from 'solid-js';
import { createStore, produce } from 'solid-js/store';
import * as ipc from '../ipc/commands';
import { onEnvItem, onTectonicProgress } from '../ipc/events';
import type { EnvAction, EnvItem, HardwareInfo, IpcError } from '../ipc/types';
import { app, setApp } from '../state/app';
import { S, setSetting, setSettings } from '../state/settings';
import { notify } from '../state/notifications';
import { ai, pull, refreshStatus, startServer } from '../state/assistant';
import { Checkbox, Select } from '../components/controls';
import { PROFILE_DIFFS } from '../keyboard/defaults.vscode';
import { comboLabel, layoutFamily } from '../keyboard/labels';
import { openLink } from '../util/links';
import { fmtBytes } from '../util/text';
import { promptDialog } from '../components/Dialog';

const STEPS = ['Environnement', 'Raccourcis', 'IA locale', 'Apparence'];
const ORDER = ['texDistribution', 'latexmk', 'perl', 'engines', 'biber', 'synctex', 'tectonic', 'ollama', 'claude', 'codex', 'git', 'pwsh', 'hardware'];
const SUB = new Set(['latexmk', 'perl', 'engines', 'biber', 'synctex']);

function stateGlyph(it: EnvItem) {
  switch (it.state) {
    case 'checking': return <span class="spin" />;
    case 'found': return <span class="g g-ok" />;
    case 'warning': return <span class="g g-warn" />;
    case 'error': return <span class="g g-err" />;
    default: return <span class="g g-idle" />;
  }
}
function stateText(it: EnvItem) {
  if (it.state === 'checking') return 'recherche';
  if (it.state === 'missing') return 'absent';
  return it.version ?? (it.state === 'found' ? 'trouvé' : it.state === 'warning' ? 'à vérifier' : 'erreur');
}

function EnvStep() {
  const [items, setItems] = createStore<Record<string, EnvItem>>({});
  const [tec, setTec] = createSignal<{ r: number; t: number | null } | null>(null);
  const run = async (force: boolean) => {
    try {
      const rep = await ipc.envDetect({ force });
      setApp({ env: rep, hardware: rep.hardware });
      for (const it of rep.items) setItems(it.id, it);
    } catch (e) {
      notify('error', (e as IpcError).message);
    }
  };
  onMount(async () => {
    const u = await onEnvItem((it) => setItems(it.id, it));
    const u2 = await onTectonicProgress((p) => setTec({ r: p.receivedBytes, t: p.totalBytes }));
    onCleanup(() => { u(); u2(); });
    void run(app.onboardingForce || !app.env);
  });
  const action = async (a: EnvAction) => {
    if (a.type === 'link') return openLink(a.url);
    switch (a.command) {
      case 'tectonicDownload':
        try {
          setTec({ r: 0, t: null });
          const t = await ipc.tectonicDownload();
          notify('success', `Tectonic ${t.version} installé.`);
          setTec(null);
          void run(true);
        } catch (e) {
          setTec(null);
          notify('error', (e as IpcError).message);
        }
        break;
      case 'ollamaStart':
        await startServer();
        setTimeout(() => void run(true), 1800);
        break;
      case 'miktexAutoInstall':
        await ipc.texMiktexSetAutoinstall({ mode: 'yes' }).catch((e) => notify('error', e.message));
        break;
      case 'setTexPath': {
        const p = await promptDialog('Distribution TeX', 'Dossier contenant pdflatex.exe :', S('tex.binDir') ?? '');
        if (p) { await setSetting('tex.binDir', p); void run(true); }
        break;
      }
    }
  };
  const rows = () => ORDER.map((id) => items[id]).filter(Boolean);
  const ollama = () => items['ollama'];
  return (
    <>
      <h4>Environnement</h4>
      <p>Cartouche cherche les outils déjà installés sur ce PC. Vous pourrez modifier chaque chemin plus tard dans Réglages. Rien n'est installé sans votre clic.</p>
      <table class="det">
        <thead><tr><th>Composant</th><th>État</th><th>Détail</th><th /></tr></thead>
        <tbody>
          <For each={rows()}>
            {(it) => (
              <tr classList={{ sub: SUB.has(it.id) }}>
                <td>{it.label}</td>
                <td><span class="st">{stateGlyph(it)}{stateText(it)}</span></td>
                <td class="p" title={it.path ?? it.detail ?? ''}>{it.path ?? it.detail ?? ''}</td>
                <td class="a">
                  <Show when={it.id === 'tectonic' && tec()} fallback={
                    <For each={it.actions}>
                      {(a, i) => <button class={`btn ${i() === 0 && it.state !== 'found' && (a.type === 'command') ? 'primary' : a.label === 'Changer' || a.label === 'Documentation' ? 'ghost' : ''}`} onClick={() => void action(a)}>{a.label}</button>}
                    </For>
                  }>
                    <span class="num">{tec()!.t ? `${Math.round((tec()!.r / tec()!.t!) * 100)} %` : 'Téléchargement...'}</span>
                    <button class="btn ghost" onClick={() => void ipc.tectonicDownloadCancel()}>Annuler</button>
                  </Show>
                </td>
              </tr>
            )}
          </For>
        </tbody>
      </table>
      <Show when={ollama()?.state === 'warning' || ollama()?.state === 'missing'}>
        <div class="ob-note"><span class="g g-warn" /><span>Ollama {ollama()?.state === 'missing' ? "n'est pas installé" : 'est installé mais ne tourne pas'}. Sans lui, l'assistant reste désactivé ; la compilation, le PDF et le terminal fonctionnent normalement.</span></div>
      </Show>
      <Show when={items['texDistribution']?.state === 'missing'}>
        <div class="ob-note"><span class="g g-warn" /><span>Aucune distribution TeX trouvée. Installez MiKTeX ou TeX Live, ou utilisez Tectonic (XeTeX uniquement, environ 20 Mo).</span></div>
      </Show>
    </>
  );
}

function KeysStep() {
  const sample = ['Ctrl+Backquote', 'Ctrl+Slash', 'Alt+BracketRight', 'Ctrl+Period'];
  return (
    <>
      <h4>Raccourcis</h4>
      <p>Le profil TeXstudio est le socle. Le profil VS Code / Overleaf ne change que les combinaisons ci-dessous.</p>
      <div class="profile-pick">
        <label class="radio-card" classList={{ on: S('keyboard.profile') === 'texstudio' }}>
          <input type="radio" name="profile" checked={S('keyboard.profile') === 'texstudio'} onChange={() => void setSetting('keyboard.profile', 'texstudio')} />TeXstudio (recommandé)
        </label>
        <label class="radio-card" classList={{ on: S('keyboard.profile') === 'vscode' }}>
          <input type="radio" name="profile" checked={S('keyboard.profile') === 'vscode'} onChange={() => void setSetting('keyboard.profile', 'vscode')} />VS Code / Overleaf
        </label>
      </div>
      <table class="det">
        <thead><tr><th>Action</th><th>TeXstudio</th><th>VS Code / Overleaf</th></tr></thead>
        <tbody><For each={PROFILE_DIFFS}>{(d) => <tr><td>{d.action}</td><td class="p">{d.texstudio}</td><td class="p">{d.vscode}</td></tr>}</For></tbody>
      </table>
      <p class="ob-kb">Disposition détectée : <b>{layoutFamily() === 'azertyFr' ? 'AZERTY français' : 'QWERTY'}</b>. Aperçu des libellés : <For each={sample}>{(s) => <kbd>{comboLabel(s)}</kbd>}</For>
        <Select value={S('keyboard.layout')} options={[{ value: 'auto', label: 'Automatique' }, { value: 'azertyFr', label: 'AZERTY français' }, { value: 'qwertyUs', label: 'QWERTY US' }]} onChange={(v) => void setSetting('keyboard.layout', v)} />
      </p>
    </>
  );
}

function AiStep() {
  const hw = (): HardwareInfo | null => app.hardware;
  const preset = () => S('performance.preset');
  const models = [
    { name: 'qwen3.5:4b', size: 2.6e9, role: 'Chat, portable' },
    { name: 'qwen3.5:9b', size: 5.4e9, role: 'Chat, bureau' },
    { name: 'qwen2.5-coder:1.5b-base', size: 0.99e9, role: 'FIM (v1)' },
    { name: 'qwen2.5-coder:7b-base', size: 4.7e9, role: 'FIM (v1)' },
  ];
  onMount(() => { if (!hw()) void ipc.sysHardware().then((h) => setApp('hardware', h)).catch(() => undefined); void refreshStatus(true); });
  const gpu = () => hw()?.gpus[0];
  const installed = (n: string) => ai.models.some((m) => m.name === n);
  const pulling = (n: string) => Object.values(ai.pulls).find((p) => p.model === n);
  return (
    <>
      <h4>IA locale</h4>
      <p>Préréglage recommandé d'après le matériel : <b>{hw()?.recommendedPreset === 'desktop' ? 'Bureau' : 'Portable'}</b>
        {hw() ? ` (${Math.round(hw()!.ramBytes / 1024 ** 3)} Go de RAM, ${gpu()?.integrated ? 'GPU intégré' : `GPU ${fmtBytes(gpu()?.dedicatedVramBytes ?? 0)}`})` : ''}.
        Le préréglage règle la compilation automatique, le cache du PDF, le contexte du modèle et le défilement du terminal.</p>
      <div class="profile-pick">
        <label class="radio-card" classList={{ on: preset() === 'portable' }}><input type="radio" checked={preset() === 'portable'} onChange={() => void setSetting('performance.preset', 'portable')} />Portable</label>
        <label class="radio-card" classList={{ on: preset() === 'desktop' }}><input type="radio" checked={preset() === 'desktop'} onChange={() => void setSetting('performance.preset', 'desktop')} />Bureau</label>
      </div>
      <table class="det">
        <thead><tr><th>Modèle</th><th>Usage</th><th>Taille</th><th /></tr></thead>
        <tbody>
          <For each={models}>
            {(m) => (
              <tr>
                <td class="p">{m.name}</td><td>{m.role}</td><td class="num">{fmtBytes(m.size)}</td>
                <td class="a">
                  <Switch fallback={<button class="btn" disabled={ai.status?.state !== 'online' || !S('ai.enabled')} onClick={() => void pull(m.name)}>Télécharger</button>}>
                    <Match when={installed(m.name)}><span class="st"><span class="g g-ok" />installé</span></Match>
                    <Match when={pulling(m.name)}>
                      <span class="num">{pulling(m.name)!.totalBytes ? `${Math.round(((pulling(m.name)!.completedBytes ?? 0) / pulling(m.name)!.totalBytes!) * 100)} %` : '...'}</span>
                    </Match>
                  </Switch>
                </td>
              </tr>
            )}
          </For>
        </tbody>
      </table>
      <Show when={ai.status && ai.status.state !== 'online'}><div class="ob-note"><span class="g g-warn" /><span>Ollama ne répond pas : démarrez-le à l'étape Environnement pour télécharger un modèle.</span></div></Show>
      <div style={{ 'margin-top': '12px' }}><Checkbox checked={!S('ai.enabled')} onChange={(v) => void setSetting('ai.enabled', !v)} label="Ne pas utiliser d'IA locale" /></div>
    </>
  );
}

function AppearanceStep() {
  return (
    <>
      <h4>Apparence</h4>
      <p>Tout reste modifiable dans Réglages &gt; Apparence.</p>
      <div class="profile-pick">
        <For each={[['system', 'Système'], ['light', 'Clair'], ['dark', 'Sombre']] as const}>
          {([v, l]) => (
            <label class="radio-card theme-card" classList={{ on: S('appearance.theme') === v }}>
              <input type="radio" checked={S('appearance.theme') === v} onChange={() => void setSetting('appearance.theme', v)} />
              <span class={`theme-swatch ${v}`} aria-hidden="true"><i /><i /><i /></span>{l}
            </label>
          )}
        </For>
      </div>
      <div class="srow"><div><div class="lab">Densité</div><div class="desc">Compacte : lignes de 22 px. Confort : 26 px.</div></div>
        <div class="ctl"><Select value={S('appearance.density')} options={[{ value: 'compact', label: 'Compacte' }, { value: 'comfort', label: 'Confort' }]} onChange={(v) => void setSetting('appearance.density', v)} /></div></div>
      <div class="srow"><div><div class="lab">Taille de police de l'éditeur</div></div>
        <div class="ctl"><Select value={S('editor.fontSize')} options={[11, 12, 13, 14, 15, 16, 18].map((n) => ({ value: n, label: `${n} px` }))} onChange={(v) => void setSetting('editor.fontSize', v)} /></div></div>
    </>
  );
}

export default function Onboarding() {
  const [step, setStep] = createSignal(0);
  const [done, setDone] = createStore<boolean[]>([false, false, false, false]);
  const finish = async () => {
    await setSettings({ 'onboarding.completed': true }).catch(() => undefined);
    setApp({ onboardingForce: false });
    const { isOpen } = await import('../state/project');
    setApp('screen', isOpen() ? 'project' : 'welcome');
  };
  const next = () => {
    setDone(produce((d) => { d[step()] = true; }));
    if (step() < 3) setStep(step() + 1);
    else void finish();
  };
  return (
    <div class="ob">
      <nav class="ob-steps" aria-label="Étapes">
        <h3>Mise en route</h3>
        <For each={STEPS}>
          {(s, i) => (
            <button class="ob-step" classList={{ on: step() === i(), done: done[i()] }} aria-current={step() === i() ? 'step' : undefined} onClick={() => setStep(i())}>
              <span class="sn">{done[i()] && step() !== i() ? '✓' : i() + 1}</span>{s}
            </button>
          )}
        </For>
      </nav>
      <div class="ob-main">
        <div class="ob-content">
          <Switch>
            <Match when={step() === 0}><EnvStep /></Match>
            <Match when={step() === 1}><KeysStep /></Match>
            <Match when={step() === 2}><AiStep /></Match>
            <Match when={step() === 3}><AppearanceStep /></Match>
          </Switch>
        </div>
        <div class="ob-foot">
          <button class="btn ghost" onClick={() => void finish()}>Tout passer</button>
          <span class="grow" />
          <Show when={step() > 0}><button class="btn ghost" onClick={() => setStep(step() - 1)}>Précédent</button></Show>
          <button class="btn" onClick={() => (step() < 3 ? setStep(step() + 1) : void finish())}>Passer</button>
          <button class="btn primary" onClick={next}>{step() < 3 ? 'Continuer' : 'Terminer'}</button>
        </div>
      </div>
    </div>
  );
}
