<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Palier 1b, Track B (interface) : rapport

Branchement de la couche fournisseurs d'IA dans l'interface SolidJS, developpe et verifie
contre le faux backend (`VITE_IPC_MOCK=1`), sans toucher a `src-tauri/` ni `crates/` (Track A).

## 1. Contrat IPC (65 -> 70)

- `src/ipc/commands.ts` : ajout des 5 noms a `COMMAND_NAMES` (`provider_list`, `provider_upsert`,
  `provider_remove`, `provider_set_key`, `provider_models`) et des wrappers types correspondants.
  Commentaire d'en-tete passe a 70 commandes.
- `src/ipc/types.ts` : ajout de `ProviderKind = 'ollama' | 'openaiCompat' | 'anthropic'`,
  `ProviderInfo`, `ProviderUpsertReq`, et champ optionnel `providerId?: string | null` sur `ChatStartReq`.
- `tests/unit/diff-compile-contract.test.ts` : comptage mis a jour (70 commandes, 21 evenements).
- Verification d'alignement avec Track A (`src-tauri/src/ipc/types.rs`, `provider/mod.rs`) : noms de
  champs camelCase identiques (`baseUrl`, `defaultModel`, `isRemote`, `hasKey`), enum `ProviderKind`
  en camelCase, `ChatStartReq.providerId`. Les 5 commandes sont enregistrees des deux cotes.

## 2. Faux backend (`src/ipc/mock/`)

- `fixtures.ts` : liste initiale de fournisseurs (Ollama local id fixe `ollama` + un exemple distant
  compatible OpenAI sans cle, pour illustrer l'etat « sans cle »), et listes de modeles simulees par
  type (`remoteModelsFor`).
- `index.ts` : etat fournisseurs en memoire. Configuration persistee en localStorage (jamais de cle).
  Les cles sont reduites a un booleen `hasKey` tenu en session, comme le coeur n'expose jamais la cle.
  - `provider_set_key` : cle vide => suppression ; sinon enregistre seulement le booleen.
  - `provider_models` : local => comportement de `ollama_list_models` ; distant sans cle => `restricted` ;
    scenario `providerUnreachable` => `network` (hote injoignable) ; scenario `providerNoModels` => liste vide.
  - `ai_chat_start` : si `providerId` distant, routage vers `remoteChat` (flux delta/done simule, controles
    enabled/hasKey/injoignable). Absent ou `ollama` => chemin Ollama local inchange.
- `scenarios.ts` : ajout de `providerUnreachable` et `providerNoModels`. Les scenarios existants restent verts.

## 3. Reglages (`src/settings/`)

Nouvelle categorie « Fournisseurs d'IA » (`schema.ts`), rendue par `ProvidersSection.tsx` (comme
`KeybindingsEditor` pour les raccourcis), accessible aussi via `#providers`.
- Tableau : fournisseur, type, hote, actif (case a cocher), cle presente (Oui/Non ou « — » pour le local),
  actions Tester / Modifier / Supprimer (Supprimer absent pour le local).
- Formulaire ajout/edition : libelle, type (Ollama local / compatible OpenAI / Anthropic), URL de base,
  modele par defaut, actif.
- Cle API : saisie masquee (`type=password`), jamais reaffichee, posee ou effacee via `provider_set_key`
  (separee de `provider_upsert`). Bouton « Effacer la cle » en edition.
- Bouton « Tester » : appelle `provider_models` et affiche la liste des modeles ou l'erreur en ligne.
- Esthetique conservee : angles nets, filets, pas d'encadre arrondi (reutilise `.kb-table`, `.field-in`).

## 4. Chat (`src/assistant/`)

- `ProviderPicker.tsx` : selecteur de fournisseur a cote du `ModelPicker`, groupe Local / Distant,
  badge « distant », entree « Gerer les fournisseurs... » qui ouvre les reglages.
- `ModelPicker.tsx` : la liste des modeles vient du fournisseur actif (`provider_models` en cache pour
  un distant ; liste Ollama existante pour le local), avec « Actualiser la liste ».
- Etat partage `src/state/providers.ts` : liste, cles, modeles distants en cache, fournisseur actif,
  modele choisi par fournisseur, consentement d'egress.
- `state/assistant.ts` : `send()` choisit le modele selon le fournisseur actif et passe `providerId`
  dans `ai_chat_start`. Par defaut le fournisseur actif est Ollama local : le chat Ollama est inchange.

## 5. Garde-fou d'egress visible

- Indicateur « Envoi distant vers <libelle> <hote> » (bande `--warn`) au-dessus du composeur des que le
  fournisseur actif est `isRemote`. Aucun indicateur pour Ollama local.
- Avertissement au premier envoi vers un fournisseur distant (boite de dialogue), consentement memorise
  par id de fournisseur en localStorage (`cartouche:egress-consent`, lecture/ecriture sous try/catch).

## 6. Etats couverts

Fournisseur sans cle (« Cle API requise »), hote injoignable (erreur de `provider_models`, scenario
`providerUnreachable`), aucun modele (`providerNoModels`), fournisseur desactive, chargement des modeles.

## 7. Captures (`docs/screenshots/`, mode simule, sombre + clair)

- `palier1b-settings-providers-{dark,light}.png` : section Reglages (tableau + resultat de « Tester »).
- `palier1b-settings-providers-form-{dark,light}.png` : formulaire d'ajout/edition.
- `palier1b-chat-provider-{dark,light}.png` : selecteur de fournisseur + indicateur d'envoi distant.
- `palier1b-chat-provider-menu-{dark,light}.png` : menu du selecteur (Local / Distant).

## 8. Verifications

- `npx tsc --noEmit` : OK.
- `npm run lint` : OK.
- `npx vitest run` : 78 tests OK (9 fichiers).
- `npm run build` : OK, budget respecte (237,6 Ko gzip / 250 Ko ; le store `providers` et la section
  Reglages restent hors du graphe initial).

## 9. Note pour Track A

Aucune divergence de contrat : les types TS suivent exactement la table du spec et correspondent deja aux
types Rust ajoutes (verifie par lecture). Les deux scenarios ajoutes (`providerUnreachable`,
`providerNoModels`) sont purement cote faux backend et sans impact sur le coeur. Point d'attention
d'integration : le frontend identifie le Ollama integre par `isRemote === false` (il tolere n'importe
quel id, y compris l'id `ollama`), et traite `providerId` absent ou local comme le chemin Ollama.
