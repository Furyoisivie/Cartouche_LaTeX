# Rapport Track B (frontend)

Périmètre : tâches B1 à B12 du cahier des charges (§8.3), frontend SolidJS 1.9 + TypeScript 6 + Vite 8, branché sur le contrat IPC figé (§3.4 : 64 commandes, 21 événements, 2 canaux). Tout le développement a été fait contre le backend simulé (`VITE_IPC_MOCK=1`), sans toucher aux fichiers de Track A. Environ 15 000 lignes dans 126 fichiers sous `src/`.

## 1. Ce qui est fait

**Coque (B1, B2)**
- Barre de titre HTML (menus Alt+lettre, repli "Menu" sous 1200 px, sélecteur de recette, bouton Compiler/Arrêter, Disposition, boutons de fenêtre 46 x 32 px, Snap Layouts sur `#win-max`).
- Barre d'activité avec registre (vues v1 réservées), barre latérale (Structure, Fichiers, Recherche, Fichiers ouverts), séparateurs avec minimums UX 4.1.
- Dock PDF, assistant en colonne au-delà de 1400 px (hystérésis 40 px) ou en onglet du dock en dessous, panneau bas (Terminal, Problèmes, Journal, Sortie IA), barre d'état (cellules UX 3.8), 4 préréglages de disposition.
- Jetons et styles repris de `mockup.html` et `mockup_states.html` : IBM Plex embarqué localement (`@fontsource`), filets fins, rayon 0 sur la structure et 2 px au plus sur les contrôles, thèmes clair et sombre, densité confort, `forced-colors`.

**Éditeur (B3, B4)**
- CodeMirror 6 avec le mode stex, coloration, repliement (sections, environnements, `%BEGIN_FOLD`), complétion (environ 400 commandes, environnements, `\ref`, `\cite`, chemins).
- Insertions et éditions LaTeX (ED-07 à ED-10), renommage synchronisé `\begin`/`\end`.
- Scission en deux groupes avec un état canonique par tampon, fil d'Ariane, onglets.
- Enregistrement conditionnel (`expectedHash`), bandeau de conflit (Fusionner, Comparer), rechargement externe minimal avec gouttière "agent" et texte précédent consultable.
- DiffController unique (Accepter/Rejeter par bloc et en totalité, Alt+Y/Alt+N, un seul Ctrl+Z).

**Clavier et palette (B5)**
- Répartiteur unique en phase de capture avec pile de portées (diff, complétion, zone focalisée, global), accords à deux temps (1,5 s), règle AltGr (KEY-04), liste blanche du terminal (TRM-07), suppression des accélérateurs du navigateur.
- Profils TeXstudio et VS Code complets, libellés AZERTY/QWERTY (Keyboard Map API puis tables statiques), éditeur de raccourcis avec conflits, import et export.
- Palette (Ctrl+Shift+P, F1, préfixes `>` `@` `#` `:` `?` `projet:`) et ouverture rapide (Ctrl+P), correspondance floue.

**Compilation et PDF (B6 à B8)**
- Compilation F5, F6, F8, Shift+F5 et automatique (`onSave`, `idle`, avec debounce), réducteur d'état pur, annonces pour lecteur d'écran.
- Diagnostics CM6 avec infobulle, Problèmes filtrables, Journal, navigation F4/Shift+F4.
- Visionneuse PDF.js chargée à la demande, worker local, double tampon sans clignotement, rendu paresseux (pages visibles plus une), cache LRU, modes d'ajustement.
- Règles graduées en cm alignées au pixel physique, repère de dimension SyncTeX avec fondu.
- SyncTeX avant (suivi du curseur, désactivé automatiquement au-delà de 30 ms) et inverse (Ctrl+clic avec mot indice), Ctrl+Maj+clic copie les coordonnées en cm.

**Terminal (B9)**
- xterm.js 6 chargé à la demande (fit, search, unicode11, web-links, webgl), 5 profils avec détection et grisé, onglets.
- Liens `fichier.tex:42`, copier/coller, rattachement après rechargement, confirmation à la fermeture.

**Assistant (B10)**
- Panneau Ollama : états hors ligne, non installé et sans modèle ; sélecteur et téléchargement de modèle ; chat en flux avec Markdown incrémental (markdown-it à la demande).
- Étiquettes de contexte avec budget de jetons et troncature autour du curseur, mentions `@`.
- Blocs de code avec Insérer, Remplacer et Appliquer en diff ; "Expliquer" et "Corriger avec l'IA" (réponse JSON, diff, recompilation) ; historique des conversations.

**Réglages, onboarding, états (B11)**
- Onglet Réglages (portées utilisateur et projet, recherche, catégories v1 en lecture seule).
- Onboarding avec détection progressive de l'environnement (planche 2), écran d'accueil, bandeau de confiance, notifications, tous les états vides de la table UX 7.

**Mesures (B12)**
- Marques `jsStart`, `firstPaint`, `editorInteractive`, `projectOpenRequested`, `projectInfo`, `fileTreeRendered`, `compileRequested`, `compileFinished`, `pdfPainted:<buildId>`, `synctexForward`, `aiRequestSent`, `aiFirstToken`.
- Tâches longues, envoi par `app_metrics_report`, panneau Développeur.

## 2. Résultats de build et de tests

| Vérification | Résultat |
|---|---|
| `npx tsc --noEmit` | propre |
| `npx eslint src tests` | propre |
| `npm run build` | propre, sans avertissement (les imports dynamiques sans effet ont été rendus statiques) |
| PERF-08 (`scripts/check-bundle.mjs`) | JS initial 708,3 Ko, **234,8 Ko gzip** pour un budget de 250 Ko |
| UI-11 (même script) | PDF.js, xterm.js, markdown-it, Réglages et onboarding hors du graphe initial |
| `npx vitest run` | **57 tests verts**, 4 fichiers (`tests/unit/`) |
| Fumée Chromium (`node scripts/smoke-mock.mjs`) | tout est vert, aucune erreur JavaScript |

**Couverture des tests unitaires**
- correspondance floue, dont 20 000 entrées ;
- clavier : normalisation, AltGr avec les caractères AZERTY, libellés AZERTY/QWERTY, profils, résolution par portée, accords, remappage ;
- colonnes UTF-16 ;
- insertions et éditions LaTeX sur `EditorState` ;
- DiffController (tout accepter, tout rejeter, par bloc, un seul Ctrl+Z) ;
- réducteur de compilation ;
- contexte et budget de l'assistant ;
- instantané du prompt système ;
- découpage Markdown ;
- coordonnées PDF et graduations ;
- tampons et changement minimal ;
- repliement ;
- étendue des diagnostics ;
- liens et clavier du terminal ;
- tri et navigation des Problèmes ;
- contrat : 64 commandes, 21 événements, toutes implémentées par le backend simulé.

**La fumée couvre**
- compilation réussie et en échec ;
- SyncTeX avant et inverse ;
- écho du terminal, et F5 depuis le terminal ;
- chat en flux, puis diff, puis acceptation ;
- palette et ouverture rapide ;
- F4 ;
- assistant en onglet à 1366 px ;
- écriture par un agent ;
- onboarding ;
- Ollama hors ligne, absence de TeX ;
- Réglages.

## 3. Captures (`docs/screenshots/`)

- `1440x900-dark.png`, `1440x900-dark-synctex.png`, `1440x900-dark-diff.png`
- `1440x900-light.png`, `1440x900-light-failure.png`
- `1366x768-dark.png`, `1366x768-dark-assistant.png`, `1366x768-light.png`, `1366x768-light-assistant.png`
- `onboarding-dark.png`, `welcome-dark.png`, `settings-light.png`, `states-offline-notex-light.png`

Les captures sont régénérées par `npm run build:mock && npm run preview:mock`, puis `node scripts/smoke-mock.mjs --shots`.

## 4. Ce qui est simulé ou réservé

**Backend simulé** (`src/ipc/mock/`)
- Implémente les 64 commandes, les 21 événements et les 2 canaux sur un vrai projet de démonstration.
- Les fixtures (PDF, `synctex.json`, journal) sont générées par `scripts/gen-mock-fixtures.mjs` avec pdflatex.
- 12 scénarios `?scenario=` : compileSuccess, compileFailure, noTex, ollamaOffline, ollamaNotInstalled, agentWrites, miktexInstall, firstRun, welcome, untrusted, noModel, compileStalled. Le paramètre `?mockSpeed=` accélère les délais.

**Ce que le mode simulé ne reproduit pas**
- Le terminal est un faux shell (`ls`, `echo`, `agent`, `colors`, `exit`) ; le profil claude simule une écriture d'agent.
- "Corriger avec l'IA" reçoit une réponse JSON construite localement.
- Les dialogues natifs (ouvrir un dossier, importer des raccourcis) sont remplacés par des invites texte.
- Les liens externes s'ouvrent avec `window.open`.

**Surfaces v1 et v2 réservées, visibles et désactivées, jamais exécutées**
- FIM, édition en ligne (Ctrl+Alt+K) et Base de connaissances.
- Serveur MCP, agents et pont IDE Claude Code.
- Vues Labels et Snippets.
- Les raccourcis `v1.*` sont réservés dans les profils pour éviter les conflits futurs.

**Non vérifiable ici** (environnement Linux, sans WebView2 ni Windows)
- Snap Layouts, accélérateurs WebView2, mise à l'échelle Windows, contraste élevé réel, Claude Code et Codex réels, budgets PERF mesurés sur la machine de référence.
- Ces points sont listés dans `docs/recette.md`.

## 5. Notes d'intégration pour Track A

1. **Contrat.** Vérification croisée avec le code actuel de Track A : les 64 commandes de `COMMAND_NAMES` existent dans `src-tauri/src/ipc/commands/`, et les 21 événements sont émis sous les mêmes noms. Aucune demande de modification de contrat n'a été nécessaire : `docs/contract_change_requests.md` n'a pas été créé.
2. **Arguments.** Toutes les commandes reçoivent `{ req }`. Les canaux s'appellent `onData` (`pty_spawn`, `pty_attach`) et `onEvent` (`ai_chat_start`), ce qui correspond aux signatures Rust `on_data` et `on_event`.
3. **PtyData.** `ptyDataToBytes` (`src/ipc/channels.ts`) accepte un `ArrayBuffer` (cas nominal `InvokeResponseBody::Raw`), un tableau de nombres, ou une chaîne (repli `CARTOUCHE_PTY_TEXT=1`, TRM-02).
4. **`env_detect`.** Appelé au démarrage avec `force: false` : le cœur doit renvoyer le rapport en cache sans réémettre `env://item`. L'onboarding et le bouton "Relancer la détection" passent `force: true` et attendent les événements progressifs.
5. **`workspace_set`.** Le blob est opaque côté Rust (`serde_json::Value`, conforme) et contient `{ layout, editors, pdf: { zoom, fit, page }, terminal: { profiles: [{ profileId, args }] } }`. Il est écrit avec un debounce de 1 s, puis vidé dans le garde de fermeture avant `window.close`.
6. **Fenêtre.** `tauri.conf.json` a déjà `visible: false`, `decorations: false` et `useHttpsScheme: true`. Le frontend appelle `window.show()` dans la trame qui suit le premier rendu, et aussi en cas d'échec du démarrage (message d'erreur affiché). `useHttpsScheme` est nécessaire à la Keyboard Map API (libellés AZERTY exacts) ; sans lui, les tables statiques prennent le relais.
7. **Snap Layouts.** `tauri-plugin-snap-layout` est attaché dans `src/shell/TitleBar.tsx` (import dynamique, sans effet hors Windows). Le plugin Rust doit être enregistré côté `src-tauri`.
8. **Clavier.** Interprétation de KEY-02 et KEY-03, documentée dans `src/keyboard/keymap.ts` :
   - les lettres sont résolues par `event.key`, donc Ctrl+A reste la lettre A en AZERTY ;
   - la ponctuation et les chiffres sont résolus par `event.code` ;
   - les combinaisons AltGr produisant un caractère ne sont jamais des raccourcis.

   Le répartiteur annule les accélérateurs du navigateur, mais le build release doit aussi les désactiver côté WebView2 (WIN-04).
9. **Erreurs attendues par l'interface.** Le frontend s'appuie sur les codes `IpcError` suivants :
   - `conflict` (bandeau de conflit, suspension de l'enregistrement automatique) ;
   - `noProject` et `unavailable` (compilation) ;
   - `notFound` (fichier supprimé) ;
   - `outsideProject` ;
   - `untrusted` (bandeau de confiance).

   Les messages sont affichés tels quels : ils doivent être en français.
10. **Mesures.** `mark()` envoie par lots via `app_metrics_report`, avec des horodatages `performance.timeOrigin + performance.now()` (§3.4). PERF-04 suppose que `CompileResult.finishedAtMs` utilise la même horloge.
11. **Pour la liste §8.5.** Le frontend réel démarre avec `npm run tauri dev` (sans `VITE_IPC_MOCK`), et `isMock()` vaut alors faux. Les points 4 à 14 de la liste se déroulent avec `docs/recette.md`.

## 6. Commandes utiles

```
npm run dev:mock          # serveur de développement avec backend simulé (port 1420)
npm run build             # tsc + vite build + contrôle du budget (PERF-08, UI-11)
npm run build:mock && npm run preview:mock   # build simulé servi sur 127.0.0.1:4173
npm test                  # Vitest
node scripts/smoke-mock.mjs [--shots]         # fumée Chromium et captures
```
