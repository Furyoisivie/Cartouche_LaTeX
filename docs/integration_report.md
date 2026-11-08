# Rapport d'intégration de Cartouche

Date : 8 novembre 2026. Branche `master`, après les commits de Track A et Track B.

## 1. Banc d'essai

L'application **réelle** (frontend de production, sans backend simulé) est pilotée sous Linux par WebDriver :

| Élément | Version ou réglage |
|---|---|
| Système | Ubuntu 24.04 (bac à sable), Xvfb `:99` en 1600 x 1000 |
| WebView | WebKitGTK 2.52.6 (`libwebkit2gtk-4.1`) |
| Pilotage | `tauri-driver` 2.0.4 + `WebKitWebDriver` (paquet `webkit2gtk-driver`) |
| Application | `cargo build -p cartouche --features tauri/custom-protocol` (frontend `dist/` embarqué) |
| TeX | TeX Live 2023 (Debian), `texlive-lang-french` ajouté pour babel-french |
| Ollama | faux serveur `tests/e2e/fake-ollama.mjs` (flux NDJSON coupé au milieu des caractères multi-octets) |
| Projet de référence | copie de `src/ipc/mock/project/` (5 fichiers `.tex`, `\input`, `cleveref`, `siunitx`, accents) |

Commandes :

```
Xvfb :99 -screen 0 1600x1000x24 &
CARTOUCHE_CONFIG_DIR=/tmp/cfg DISPLAY=:99 tauri-driver --port 4444 &
node tests/e2e/fake-ollama.mjs 11434 &
PROJECT=/tmp/projet SHOTS=/tmp/shots node scripts/wd-real.mjs scripts/integration-real.mjs /tmp/projet
THEME=dark W=1440 H=900 OUT=docs/screenshots node scripts/wd-real.mjs scripts/shots-real.mjs /tmp/projet
```

`/tmp/cfg/config/settings.json` contient `{"onboarding.completed": true, "ai.ollamaHost": "http://127.0.0.1:11434"}`.

Les clics passent par le DOM, les frappes par les actions W3C de WebDriver (vrais événements clavier de WebKitGTK), les vérifications par l'IPC réel (`window.__TAURI_INTERNALS__.invoke`) et par des écouteurs `plugin:event|listen`. Limite connue : WebKitWebDriver synthétise les caractères non ASCII avec `keyCode = 0`, que xterm.js ignore (un vrai clavier ne produit jamais ce cas). Le test UTF-8 du terminal passe donc par `printf` avec des octets en octal.

## 2. Liste de contrôle du §8.5

Légende : **[x]** vérifié ici dans l'application réelle ; **[~]** vérifié en partie (le reste demande Windows ou un outil absent) ; **[ ]** non vérifiable ici, à faire sur le PC Windows (voir `docs/BUILD_WINDOWS.md` §7).

| # | État | Preuve |
|---|---|---|
| 1 | [~] | `npm run build` sans avertissement (234,8 Ko gzip pour un budget de 250 Ko) ; `cargo build` sans avertissement ; frontend réel démarré, `app_bootstrap` réussit, `ipcVersion = 1`, `platform = linux`. `cargo tauri build --debug` (empaquetage Windows) non exécuté. |
| 2 | [x] | `cargo test -p cartouche --test ipc_contract` : 5 tests verts ; `python3 scripts/check-ipc-examples.py` : « 60 exemples conformes à src/ipc/types.ts » ; 64 commandes et 21 événements identiques. Vérification croisée supplémentaire : pour les 64 commandes, les noms d'arguments Rust (`req`, `on_data`, `on_event`) et ceux des appels TS (`{ req }`, `onData`, `onEvent`) concordent (script d'analyse, aucun écart). |
| 3 | [x] | Aucune occurrence de « non implémenté », `unimplemented!` ou `todo!` dans `src-tauri/src`. |
| 4 | [x] | `project_open` : racine `rapport.tex` ; onglet `rapport.tex` ; Structure de 28 lignes dont « Dimensionnement de la motorisation » ; barre d'état « Racine : rapport.tex ». |
| 5 | [x] | Saisie réelle puis Ctrl+S : `fs://changed` pour `rapport.tex` avec `external = false` ; une seule compilation `save` ; pas de bandeau. (Les autres changements du même lot, `rapport.pdf` copié et `.cartouche/workspace.json`, sont marqués `external = true` : sans effet, ces chemins ne sont pas des sources.) |
| 6 | [~] | Écriture hors application dans `sections/introduction.tex` : `fs://changed` avec `external = true`, bandeau « Modifié sur le disque par un autre processus » visible (capture `real-1440x900-failure.png`). Cas du tampon sale avec Fusionner/Comparer : couvert par les tests unitaires (`buffers`, `fs_conflict`), non rejoué ici. |
| 7 | [~] | F5 : succès en 1,8 à 2,1 s, latexmk pdfLaTeX, « Compilé en 1,8 s » ; Shift+F5 puis `compile_cancel` : `cancelled` en 17 à 72 ms, **aucun** `pdflatex`, `latexmk` ou `perl` résiduel (`pgrep`). Compilation `save` (point 5) et `external` (point 12) vérifiées. F6, F8, `idle`, MiKTeX en mode « Non », recette directe sans Perl : à faire sous Windows (MiKTeX absent). |
| 8 | [x] | `\undefinedcommand` inséré à la ligne 5 de `sections/commande.tex` (fichier inclus dans un sous-dossier) puis F5 : `failure`, diagnostic `sections/commande.tex:5 Undefined control sequence.`, 2 lignes dans Problèmes, F4 ouvre `commande.tex`, 1 soulignement d'erreur, bandeau « Échec de compilation. Aperçu de la dernière compilation réussie ». Chemins avec espaces et accents : tests Rust `project_compile` / `compile_integration` (TeX réel). |
| 9 | [~] | PDF servi par `cartouche://localhost/pdf/<buildId>` et rendu (canvas) ; requête `Range: bytes=0-99` : HTTP 206, 100 octets, `bytes 0-99/209045` ; deux compilations successives (F5 puis `save`) produisent deux `buildId` distincts ; la rétention des deux derniers est couverte par les tests Rust du cache PDF. PDF de 30 Mo : non rejoué. |
| 10 | [~] | `synctex_forward` ligne 18 de `dimensionnement.tex` : page 5, y = 385,9 pt ; `synctex_inverse` au centre du rectangle : `sections/dimensionnement.tex:20` (même équation). PDF de 200 pages, repli CLI forcé, Tectonic seul : non rejoués (tests Rust `synctex` et `synctex_svc`). |
| 11 | [~] | **Bogue a corrigé** : clic sur « Shell » (état vide) : `pty_spawn` appelé, invite bash affichée ; saisie réelle `printf ... "$TERM" > term-out.txt` : le fichier contient `é€ xterm-256color` (UTF-8 de bout en bout) ; F5 avec le focus dans le terminal : compilation `manual`, pas de rechargement de la page. Profils détectés : `powershell`, `cmd`, `ollama`, `claude`, `codex` (grisé, absent). Claude Code réel, liens `fichier.tex:42`, rattachement après rechargement, confirmation de fermeture : à faire sous Windows. |
| 12 | [x] | Rafale de 10 écritures en 1,2 s dans `sections/introduction.tex` : **une seule** compilation `external`. |
| 13 | [~] | Faux Ollama : état `online`, 1 modèle listé, chat en flux. **Bogue c** : le flux `/api/chat` est coupé au milieu de chaque caractère multi-octets ; le bloc de code affiche `{À \qty{1000}{tr/min}}` et la fin « Coût estimé : 12 € », sans « Â ». Ollama réel (démarrage, téléchargement, contexte dépassé, Corriger avec l'IA) : à faire sous Windows. |
| 14 | [~] | Onboarding au premier lancement (dossier de configuration vide) : « Mise en route », lignes d'environnement TeX Live 2023, latexmk, Perl, moteurs, synctex, Tectonic absent, Ollama absent. `settings_set` : refus en français (« Valeur invalide pour appearance.uiScale : null ou nombre entre 0.9 et 2. », `details.key`), écriture valide dans `settings.json`. Réglages projet, rechargement externe, raccourcis : tests Rust et Vitest seulement. |
| 15 | [ ] | Windows uniquement (accélérateurs WebView2, Snap Layouts, barre de titre native, instance unique avec `.tex`). La capacité `snap-layout:default` manquait : ajoutée (voir 3.d). |
| 16 | [ ] | Budgets PERF sur la machine de référence Windows ; E2E WebdriverIO non écrit (seul le pilotage Linux `scripts/integration-real.mjs` existe). |
| 17 | [ ] | Installeur NSIS : Windows uniquement. `THIRD_PARTY_NOTICES.md` et `LICENSE` absents du dépôt (fichiers partagés non écrits par les pistes). |

Captures de l'application réelle : `docs/screenshots/real-1440x900-dark.png`, `real-1440x900-light.png`, `real-1366x768-dark.png`, `real-1440x900-failure.png`, `real-1440x900-terminal-assistant.png`.

## 3. Bogues corrigés

### a. Le terminal ne se lançait jamais dans l'application réelle

- **Cause** : `tauri.conf.json` active `freezePrototype` (`Object.freeze(Object.prototype)` avant tout script). xterm.js 6 et `@xterm/addon-webgl` exécutent à l'évaluation du module `KeyCodeUtils.toString = ...` sur un objet ordinaire. Dans un module ES (mode strict), affecter une propriété héritée non modifiable lève `TypeError: Attempted to assign to readonly property` (« override mistake »). L'import paresseux de `XtermHost` échouait donc, la promesse était rejetée en silence et `pty_spawn` n'était jamais invoqué. Le mode simulé (Chromium, sans gel) ne pouvait pas le montrer ; l'appel direct depuis la page de sonde ne chargeait pas xterm.js.
- **Correction** : plugin Vite `scripts/freeze-prototype-compat.mjs` qui réécrit `x.toString = f` en `(Object.defineProperty(x, "toString", {...}), x).toString = f` (propriété propre créée d'abord, comportement identique). `freezePrototype` est conservé. `scripts/check-bundle.mjs` échoue si une telle affectation subsiste dans `dist/`.
- **Tests** : `tests/unit/freeze-prototype.test.ts` (reproduit l'erreur dans un contexte `vm` gelé, vérifie la réécriture, l'absence de faux positifs et le code réel de xterm.js) ; `src-tauri/tests/tauri_config.rs::freeze_prototype_kept` ; point 11 ci-dessus dans l'application réelle.

### a bis. Éditeur sans mise en page dans l'application réelle (trouvé pendant l'intégration)

- **Cause** : Tauri ajoute des empreintes ou un nonce à `style-src` dans la CSP des ressources servies. Dès qu'un nonce est présent, le navigateur ignore `'unsafe-inline'` : la balise `<style>` injectée à l'exécution par CodeMirror (style-mod) n'était pas appliquée (`.cm-scroller` en `display: block`, texte de l'éditeur rejeté hors de la vue, seuls les numéros de ligne visibles).
- **Correction** : `"dangerousDisableAssetCspModification": ["style-src"]` dans `tauri.conf.json` ; `script-src` reste protégé par Tauri.
- **Test** : `src-tauri/tests/tauri_config.rs::style_src_is_not_modified_by_tauri`.

### b. Page PDF coupée à gauche sous la règle verticale

- **Cause** : la règle est déjà dans une colonne de grille distincte (16 px) et `clientWidth` l'exclut ; le défaut venait du défilement horizontal. En « Largeur du texte » (mode par défaut), la page est plus large que la vue et le défilement restait à 0 (marge gauche visible, fin des lignes coupée) ; un repère SyncTeX faisait ensuite défiler à `x - 24 px` pour cadrer l'équation, ce qui rognait le début des titres et du texte à gauche (capture d'origine).
- **Correction** (`src/pdf/Viewer.ts`, `src/pdf/coords.ts`) : en « Largeur du texte », la boîte de texte mesurée est alignée à 12 px du bord droit de la règle (`textAlignScrollLeft`), avec centrage en repli ; à chaque échange de document et à chaque ajustement. Les repères SyncTeX ne font défiler horizontalement que s'ils sortent de la vue, au minimum, et alignent leur début s'ils sont plus larges que la vue (`revealHorizontally`).
- **Tests** : `tests/unit/pdf-scroll.test.ts` (5 cas) ; vérification géométrique dans l'application réelle (zone des pages à x = 724, bord droit de la règle à x = 724) ; captures.

### c. Mosaïque « Â » dans le bloc de code de l'assistant

- **Constat** : la mosaïque n'est pas reproductible avec le code actuel, ni en mode simulé (Chromium) ni dans l'application réelle avec un flux coupé à chaque caractère multi-octets ; la capture d'origine montre `{À \qty` correct au pixel près, sur fond sombre où « À » et « Â » sont proches. Le chemin a néanmoins été audité de bout en bout :
  - Rust, chat : `NdjsonReader` accumule les octets bruts et ne décode qu'une ligne complète : correct. Test ajouté `ndjson_multibyte_character_split_across_two_chunks` (toutes les positions de coupure, espace insécable, « À », « € »).
  - Rust, PTY : `Utf8Carry` (repli texte) correct, test ajouté pour U+00A0 coupé. **Défaut réel corrigé** : `pty_attach` décodait le tampon de rattachement avec `from_utf8_lossy`, si bien qu'un caractère coupé en fin de tampon devenait U+FFFD, et sa fin, arrivée ensuite par le canal, un second U+FFFD. `split_backlog` renvoie maintenant le texte complet et envoie les octets incomplets en tête du canal, sous le même verrou que la sortie. Test `backlog_split_keeps_partial_character_for_the_channel`.
  - TS : le canal PTY transmet des octets à `term.write(Uint8Array)` (décodeur UTF-8 avec état de xterm.js) ; le chat reçoit des chaînes JSON déjà décodées. Test `tests/unit/utf8-stream.test.ts` : toutes les coupures possibles de `{À \qty 12 €}` en deux messages `ArrayBuffer`, rattachement avec reste, repli texte.
  - Bout en bout : faux Ollama `tests/e2e/fake-ollama.mjs` et point 13 de la liste.

### d. Autres écarts d'intégration

| Écart | Correction |
|---|---|
| Projet de référence non compilable avec babel-french : « : » actif casse `\cref{sec:...}` de cleveref (« Missing \endcsname ») | `\shorthandoff{:}` après `\begin{document}` dans `src/ipc/mock/project/rapport.tex` |
| « 1 erreur » affichée après une compilation **réussie** : au premier passage latexmk annonce `Missing input file 'rapport.toc'` (fichier intermédiaire qu'il produit lui-même), classé erreur | `crates/texlog` : ces lignes ne deviennent des erreurs que si latexmk échoue (`Errors, so I did not complete...`) ; fixture réelle `37_latexmk_first_run_success` (échoue sans la correction) |
| `env_detect { force: false }` réémettait `env://item` depuis le cache (note 4 de Track B) | rapport en cache renvoyé sans événement ; test `env_detect_cached_is_silent_forced_emits` |
| Messages d'erreur en anglais (`JoinError`, `serde_json`, PTY, synctex) | `IpcError::task` (message français, détail technique dans `details` et le journal) ; messages français pour les autres cas ; test `join_error_is_reported_in_french` |
| Snap Layouts : plugin enregistré sous Windows mais permission `snap-layout:default` absente (le script injecté appelle `plugin:snap-layout|update_snap_bounds`, refusé par l'ACL) | `src-tauri/capabilities/windows.json` (`platforms: ["windows"]`) ; test `snap_layout_capability_windows_only` |
| `CreateJobObjectW` (Job Object des sessions PTY) n'existe dans `windows` 0.62.2 qu'avec la fonctionnalité `Win32_Security`, absente : erreur de compilation certaine sous Windows ; `None` pour le nom n'est pas un `Param<PCWSTR>` | fonctionnalité ajoutée, `PCWSTR::null()` |

Vérifiés conformes sans changement : forme `{ req }` des 64 commandes, canaux `onData` / `onEvent`, `PtyData` en `ArrayBuffer` (nominal) ou chaîne (repli), blob `workspace_set` opaque (`serde_json::Value`, écrit dans `.cartouche/workspace.json`), `window.show()` après le premier rendu (fenêtre créée invisible, rendue visible par le frontend ; l'absence de flash blanc reste à juger à l'œil sous Windows), codes `IpcError` attendus par l'interface (`conflict`, `noProject`, `unavailable`, `notFound`, `outsideProject`, `untrusted`) avec messages français.

## 4. Vérification du code Windows

- `rustup target add x86_64-pc-windows-msvc` : **échec**, `static.rust-lang.org` est refusé par le proxy du bac à sable (HTTP 403), comme pour Track A. `cargo check --target ...` est donc impossible ; `cargo-xwin` n'aurait servi à rien sans la bibliothèque standard de la cible.
- Une vérification de types des appels Win32 extraits, compilés pour l'hôte Linux, échoue dans `windows-future` (le crate `windows` ne compile pas hors Windows) : pas de raccourci possible.
- **Relecture manuelle** contre les sources de `windows` 0.62.2, `windows-core` 0.62.2, `process-wrap` 10.0.1, `tauri-plugin-prevent-default` 6.0.1, `tauri-plugin-snap-layout` 1.0.9 et `tokio` 1.54 :
  - `GetSystemPowerStatus(*mut SYSTEM_POWER_STATUS) -> Result<()>`, `GetKeyboardLayoutNameW(&mut [u16; 9])`, `ReplaceFileW(PCWSTR, PCWSTR, PCWSTR, REPLACE_FILE_FLAGS, Option, Option)`, `CreateDXGIFactory1::<IDXGIFactory1>()`, `EnumAdapters1(u32)`, `GetDesc1()`, `DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32` contre `Flags: u32`, `OpenProcess(PROCESS_ACCESS_RIGHTS, bool, u32)`, `AssignProcessToJobObject`, `SetInformationJobObject`, `CloseHandle`, `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` : conformes.
  - `CreateJobObjectW` : **corrigé** (voir 3.d).
  - `process_wrap::tokio::{CreationFlags(PROCESS_CREATION_FLAGS), JobObject, KillOnDrop}`, `tokio::process::Command::raw_arg` (Windows) : conformes ; `process-wrap` utilise le même `windows` 0.62.2 (une seule version dans `Cargo.lock`).
  - `PlatformOptions::new().browser_accelerator_keys().general_autofill().password_autosave().default_context_menus()` et `Builder::platform` : conformes à prevent-default 6.0.1 (fonctionnalité `platform-windows`).
  - `tauri_plugin_snap_layout::init().button_id("win-max").build()` : conforme.
- **Première action sur le PC Windows** : `cargo check -p cartouche` puis `npm run tauri build` (voir `docs/BUILD_WINDOWS.md`).

## 5. Tests en fin d'intégration

| Vérification | Résultat |
|---|---|
| `cargo test --workspace` | 184 réussis, 0 échec, 5 ignorés (TeX réel, mesures) |
| `cargo test --workspace -- --include-ignored` (TeX Live 2023 présent) | **189 réussis, 0 échec** |
| `cargo clippy --workspace --all-targets -- -D warnings` | aucun avertissement |
| `cargo fmt --all --check` | conforme |
| Contrat (`ipc_contract` + `check-ipc-examples.py`) | 5 tests, 60 exemples conformes |
| `npx tsc --noEmit`, `npx eslint` | propres |
| `npx vitest run` | **70 tests**, 7 fichiers (57 avant l'intégration) |
| `npm run build` | 234,8 Ko gzip (budget 250 Ko), montage paresseux vérifié, aucune affectation incompatible avec `freezePrototype` |
| Fumée simulée (`node scripts/smoke-mock.mjs`) | 33 vérifications, 0 échec |
| Application réelle (`scripts/integration-real.mjs`) | 15 vérifications, 0 échec |

## 6. Reste à faire (hors bac à sable)

1. Sur Windows : `cargo check`, `npm run tauri build`, recette `docs/BUILD_WINDOWS.md` §7 (ConPTY, Claude Code, MiKTeX, Snap Layouts, accélérateurs, budgets PERF, installeur).
2. Fichiers partagés manquants : `LICENSE` (texte GPL-3.0), `THIRD_PARTY_NOTICES.md` (`cargo about`), `.github/workflows/ci.yml` et `release.yml`, `docs/ipc.md`.
3. E2E WebdriverIO Windows (§7.6) : `scripts/integration-real.mjs` et `tests/e2e/fake-ollama.mjs` peuvent servir de base.
