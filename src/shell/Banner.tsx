// SPDX-License-Identifier: GPL-3.0-or-later
// Bandeau de confiance du dossier (PRJ-06, UX 6.1 point 6) et bandeau de racine ambiguë.
import { For, Show } from 'solid-js';
import { chooseRoot, dismissTrust, project, setTrust } from '../state/project';

export function TrustBanner() {
  const show = () => project.info?.trust === 'unknown' && !project.trustDismissed;
  const reasons = () => (project.info?.trustReasons ?? []).map((r) => (r === 'latexmkrc' ? 'un fichier latexmkrc' : 'une demande de shell-escape')).join(' et ');
  return (
    <Show when={show()}>
      <div class="banner trust" role="alert">
        <span class="bar" />
        <span class="grow">Faire confiance à ce dossier ? Il contient {reasons()}, qui peut exécuter des commandes à la compilation. En mode restreint : pas de latexmkrc, pas de shell-escape.</span>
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
