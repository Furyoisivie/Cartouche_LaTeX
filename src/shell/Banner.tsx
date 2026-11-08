// SPDX-License-Identifier: GPL-3.0-or-later
// Bandeau de confiance du dossier (PRJ-06, UX 6.1 point 6) et bandeau de racine ambiguë.
import { For, Show } from 'solid-js';
import { chooseRoot, dismissTrust, project, setTrust } from '../state/project';
import type { TrustReason } from '../ipc/types';

const REASON_TEXT: Record<TrustReason, string> = {
  latexmkrc: 'un fichier latexmkrc',
  shellEscape: 'une demande de shell-escape',
  projectSettings: 'des réglages de compilation (.cartouche/settings.json)',
};

export function trustReasonsText(r: readonly TrustReason[]): string {
  const t = r.map((x) => REASON_TEXT[x] ?? x);
  return t.length <= 1 ? (t[0] ?? '') : `${t.slice(0, -1).join(', ')} et ${t[t.length - 1]}`;
}

export function TrustBanner() {
  const show = () => project.info?.trust === 'unknown' && !project.trustDismissed;
  const reasons = () => trustReasonsText(project.info?.trustReasons ?? []);
  return (
    <Show when={show()}>
      <div class="banner trust" role="alert">
        <span class="bar" />
        <span class="grow">Faire confiance à ce dossier ? Il contient {reasons()}, qui peut exécuter des commandes à la compilation. En mode restreint : pas de latexmkrc, pas de shell-escape, options de compilation du projet ignorées.</span>
        <button class="btn primary" onClick={() => void setTrust(true)}>Faire confiance</button>
        <button class="btn" onClick={() => void setTrust(false)}>Mode restreint</button>
        <button class="lnk" onClick={dismissTrust}>Plus tard</button>
      </div>
    </Show>
  );
}

export function AmbiguousRootBanner() {
  const show = () => project.info?.root.reason === 'ambiguous';
  return (
    <Show when={show()}>
      <div class="banner" role="status">
        <span class="bar" />
        <span class="grow">Plusieurs documents racine possibles :</span>
        <For each={project.info!.root.candidates}>{(c) => <button class="lnk" onClick={() => void chooseRoot(c)}>{c}</button>}</For>
      </div>
    </Show>
  );
}
