# Rapport Track A : cœur Rust de Cartouche

Date : 8 novembre 2026. Périmètre : `Cargo.toml` racine, `rust-toolchain.toml`, `deny.toml`, `crates/**`, `src-tauri/**`, `scripts/*.ps1` et scripts de génération de fixtures. Aucun fichier de Track B n'a été modifié.

## 1. Synthèse

- Les **64 commandes**, les **21 événements** et les **2 canaux** du contrat 3.4 sont implémentés réellement (aucune commande « non implémenté »). Une seule liste source (`src-tauri/src/ipc/mod.rs`) produit `ipc::COMMANDS` et le `generate_handler!`.
- Les trois crates pures (`texlog`, `synctex`, `texmeta`) et la crate `cartouche` compilent sous Linux et sont testées : **181 tests verts, 0 échec**, `cargo clippy --workspace --all-targets` sans avertissement, `cargo fmt` appliqué.
- L'**application Tauri complète compile et démarre sous Linux** (webkit2gtk installé par apt dans le bac à sable). Elle a été lancée sous Xvfb avec le vrai frontend de Track B (non simulé) : onboarding alimenté par `env_detect`, ouverture d'un projet en argument, compilation latexmk réelle, PDF servi par le protocole `cartouche` et affiché, plan, diagnostics, barre d'état (captures dans le bac à sable, non versionnées).
- Une **distribution TeX Live 2023 (Debian) était présente** dans le bac à sable : les tests de compilation réelle (`#[ignore]`) ont été exécutés et passent, et une fixture SyncTeX de référence a été produite avec le vrai binaire `synctex`.

## 2. Ce qui est fait, par tâche (8.2)

| Tâche | État | Remarques |
|---|---|---|
| A1 espace de travail, toolchain, squelette Tauri | Fait | `resolver = "3"`, édition 2024, toolchain `1.97.0`, profil release (`lto = "fat"`, `panic = "unwind"`), `tauri.conf.json` et `tauri.windows.conf.json` normatifs (CSP, `useHttpsScheme`, fenêtre invisible sans décorations), `capabilities/main.json`, plugins dialog, opener, log (rotation 5 x 5 Mio), window-state, single-instance (`app://open-request`), prevent-default (`Flags::debug()`, options WebView2 sous Windows), snap-layout (`#win-max`, Windows). Icônes provisoires générées. CI non écrite (fichiers partagés, voir 6). |
| A2 contrat IPC | Fait | `ipc/types.rs` (tous les types de 3.4.4), `error.rs`, `events.rs`, `examples()` (60 exemples), test `ipc_contract`. |
| A3 `crates/texlog` | Fait | 36 fixtures (34 représentatives + 2 journaux réels TeX Live 2023), fuzz 10 000 entrées sans panique, 5 Mio en 40 ms (release). |
| A4 `crates/texmeta` | Fait | Une fixture par règle UX 6.2, inclusions PRJ-04 (import, subimport, espaces, accents, cycles, commentaires), plan PRJ-05, politique PRJ-09. |
| A5 `crates/synctex` | Fait | Lecture `.synctex(.gz)`, unités, décalages, chemins ; avant/inverse ; concordance 100 % sur 7 fixtures synthétiques et **97,3 % sur la fixture réelle** comparée au binaire `synctex` (SYN-04 : 95 %). Chargement 200 pages : 14 ms, requête médiane < 1 µs (release). |
| A6 réglages | Fait | 68 clés (égalité vérifiée avec `types.ts`), bornes, préréglages Portable/Bureau, clés autorisées au niveau projet, fusion, patch tout ou rien, fichier invalide renommé, rechargement externe, raccourcis (validation du format, import/export), `workspace.json` (1 Mio max, `.cartouche/.gitignore`). |
| A7 fichiers et watcher | Fait | Encodages (BOM UTF-8, UTF-16LE, UTF-8 strict, repli Windows-1252/ISO-8859-1 par `chardetng`, commentaire `% !TeX encoding`), fins de ligne, aller-retour octet pour octet, erreur `encoding` avec position UTF-16, écriture atomique conditionnelle par hash xxh3 (`conflict` avec `diskHash`/`diskMtimeMs`), réessais sur verrou de partage, lecture seule, refus hors projet (liens symboliques compris), Corbeille ; watcher 100 ms (agrégateur propre : 1 lot par 100 ms au plus), renommages atomiques rapportés `modified`, auto-écritures `external: false`. |
| A8 projet et recherche | Fait | Ouverture dossier ou `.tex` (fichier seul), récents (20, racine explicite mémorisée), confiance (`latexmkrc`, `shell-escape`), racine, fichier actif, tampons non enregistrés (plan, racine, recherche), plan avec debounce 300 ms ; recherche `ignore` + `regex` (colonnes UTF-16, aperçu centré de 200 caractères, lots de 50 ms, annulation), remplacement disque en conservant encodage et fins de ligne. |
| A9 processus, détection TeX, système | Fait | Résolution PATH + PATHEXT + emplacements connus, `.bat`/`.cmd` via `cmd.exe /d /s /c` avec échappement `^`, Job Object + `CREATE_NO_WINDOW` (Windows) / groupe de processus (Unix), détection TeX Live / MiKTeX / Tectonic (TEX-01 à TEX-03, cache `env-cache.json`), `initexmf` AutoInstall, téléchargement Tectonic vérifié par SHA-256, matériel (RAM, DXGI), disposition clavier (KLID), alimentation. |
| A10 compilation | Fait | Recettes latexmk/direct/Tectonic, environnement des moteurs (CMP-02), orchestrateur direct sans Perl (passes, bibliographie, makeindex, 4 passes max), service (file de longueur 1, préemption manuelle, période de calme `external`, annulation de l'arbre, blocage, installation MiKTeX à 300 s), diagnostics fusionnés (log + `.blg` + sortie latexmk/Tectonic) dédupliqués et triés, succès/échec selon CMP-15, copie du PDF à côté de la racine, cache PDF 2 versions, protocole `cartouche` avec `Range`. |
| A11 SyncTeX | Fait | Index chargé après compilation et par `pdf_open_existing` (avant l'émission de `compile://finished` si moins de 150 ms), `stale`, repli CLI (`synctex view/edit`), latence médiane sur 20 requêtes. |
| A12 terminal | Fait | `portable-pty`, lecture bloquante, coalescence 8 ms / 64 Kio, canal binaire `InvokeResponseBody::Raw` (repli texte par `CARTOUCHE_PTY_TEXT=1`, décodage UTF-8 avec reste), tampon 256 Kio pour `pty_attach`, profils intégrés + utilisateur (cache 30 s), variables `CARTOUCHE_*`, `TERM`, `COLORTERM`, processus actif, arrêt de l'arbre, rattachement au Job Object (Windows). |
| A13 Ollama et conversations | Fait | Sonde (15 s, 3 s en `starting`), `ollama serve` détaché, `/api/tags` + `/api/show` (cache par digest persistant) + `/api/ps`, rôles AI-03, pull (progression 4/s, annulation, `busy`), chat en flux coalescé à 16 ms avec ordre `loading` / `delta` / un seul `done` ou `error`, erreurs AI-07 (message exact du contexte dépassé), annulation sous 100 ms, `generate_stream` (point d'extension FIM, testé) ; conversations JSONL projet ou globales. |
| A14 mesures et notifications | Fait | Marques frontend, surcoût PDF (`pdfPainted:<buildId>`), mémoire du cœur et des processus WebView2 descendants, notifications avec actions côté cœur (choix de racine ambiguë, démarrage d'Ollama, AutoInstall MiKTeX), `--dump-metrics-and-exit` (débogage). |
| A15 extensions et empaquetage | Partiel | Traits `EditorContextSource` (implémenté par `Core`), `CompileApi` (implémenté par le service), `EditProposalBroker`, `AgentHost` ; `deny.toml`. Empaquetage NSIS/MSI, `cargo about`, icônes définitives : non faits (Windows requis). |

## 3. Résultats des tests

Commande : `cargo test --workspace -- --include-ignored` (Linux x86_64, Rust 1.97, TeX Live 2023 Debian présent).

| Suite | Tests |
|---|---|
| `cartouche` (lib : fichiers, réglages, processus, compilation simulée, watcher, recherche, SyncTeX, PTY réel, Ollama `wiremock`, conversations, contrat) | 103 |
| `cartouche` intégration : `ipc_contract` 5, `fs_conflict` 4, `project_compile` 7, `pty_smoke` 3, `ollama_mock` 2, `compile_integration` 3 (TeX réel) | 24 |
| `texlog` : unitaires 13, fixtures/fuzz/perf 4 | 17 |
| `synctex` : unitaires 1, requêtes 10 (dont fixture réelle et perf) | 11 |
| `texmeta` : unitaires 13, racine 9, plan 3 | 25 |
| Doc-tests | 1 |
| **Total** | **181 passés, 0 échec** |

Sans `--include-ignored` : 176 passés, 5 ignorés (TeX réel et mesures de performance).

Points saillants :
- Contrat : les 60 exemples Rust sont **conformes à `src/ipc/types.ts`** de Track B (vérification `tsc` stricte par `satisfies`, script `scripts/check-ipc-examples.py`) ; `COMMAND_NAMES` (64) et `EVENT_NAMES` (21) de Track B égalent les listes Rust ; les 68 clés de `Settings` sont identiques.
- Compilation réelle (TeX Live 2023) : projets `simple`, `multifile` (bibtex, `\include` en sous-dossier), `subfiles`, `spaces dir` (espaces et accents), `error-undefined` (diagnostic `main.tex:4`, commande `\undefinedcommand`), `magic-xelatex` ; annulation en moins de 500 ms sans processus résiduel.
- Écriture d'un agent : une rafale de 30 écritures en 1,5 s produit **une** compilation `external` ; les écritures de `outDir` sont ignorées ; `autoMode = off` désactive le déclencheur.
- Terminal : 10 Mio de sortie relayés en moins de 3 s avec moins de 2 000 envois ; `é€` correct ; `pty_attach` restitue le tampon.
- Canal binaire du terminal vérifié **dans la vraie application** (WebKitGTK) : la sortie de `pty_spawn` arrive en `ArrayBuffer` et se décode en `"é€ xterm-256color\r\n"`.

## 4. Ce qui est simulé ou provisoire

- Aucune commande n'est un bouchon. Les points suivants sont fonctionnels mais provisoires :
  - **Fixtures de journaux** : 34 sont des journaux représentatifs écrits à la main d'après les formats TeX Live 2026 / MiKTeX 25, 2 sont réels (TeX Live 2023). La règle R5 s'applique : remplacer progressivement par de vrais journaux Windows.
  - **Fixtures SyncTeX** : 7 synthétiques (générateur `crates/synctex/tests/gen_fixtures.py`) et 1 réelle. Les cas XeLaTeX, LuaLaTeX, Tectonic, deux colonnes réelles restent à produire avec `scripts/gen-synctex-refs.ps1` (Windows) ou `scripts/gen-synctex-refs.py` (Linux).
  - **Motifs MiKTeX d'installation de paquets** (`Installing package <nom>`, `<nom> installed.`) : « à vérifier » sur MiKTeX 25 ; la détection de la fenêtre de l'installateur (`mpm`, `miktex-console`) n'est pas implémentée, seul le minuteur de 300 s pendant une installation annoncée l'est.
  - **Détection GPU** hors Windows : liste vide.
  - **Profils de terminal Unix** : `cmd` correspond à `bash -l` (libellé « Shell ») pour le développement ; les profils Windows sont ceux de TRM-03/TRM-04.
  - **Icônes** : provisoires (générées), à remplacer depuis `design/icon.svg` par `tauri icon`.
  - **Fonctionnalité `devpage`** : la page `src-tauri/devtools/index.html` existe ; pour l'utiliser, la servir sur le port 1420 (la fonctionnalité ne fait qu'afficher la fenêtre au démarrage).

## 5. Ce qui n'a pas pu être vérifié ici

- **Tout le code `#[cfg(windows)]`** n'a jamais été compilé : la cible `x86_64-pc-windows-*` n'a pas pu être installée (téléchargement de rustup bloqué). Concerne : `ReplaceFileW`, DXGI, `GetKeyboardLayoutNameW`, `GetSystemPowerStatus`, Job Object des sessions PTY, `taskkill`, options WebView2 de prevent-default, snap-layout, `CreationFlags`/`JobObject` de process-wrap, `raw_arg` pour `cmd.exe`, `tex_detect/windows.rs`. Les signatures ont été relues contre les sources des crates (`windows` 0.62.2, `process-wrap` 10.0.1, plugins) mais **un `cargo check --target x86_64-pc-windows-msvc` est la première action à mener** ; des corrections mineures sont probables.
- **ConPTY** (TRM-03 encodage UTF-8 de pwsh et cmd, `chcp 65001`), Claude Code et Codex réels dans le terminal.
- **MiKTeX** (absence de Perl réelle, AutoInstall, installations à la volée), Tectonic réel (le hash SHA-256 de l'archive 0.17.0 Windows a été calculé sur l'archive téléchargée depuis GitHub, mais l'extraction et `tectonic --version` sur Windows ne sont pas testés).
- **Ollama réel** (seul un serveur simulé `wiremock` a été utilisé ; aucun Ollama dans le bac à sable).
- **Budgets PERF** sur la machine de référence Windows, empaquetage NSIS/MSI (PERF-07), bootstrapper WebView2, Snap Layouts, accélérateurs WebView2 (WIN-04), instance unique avec un `.tex` en argument sur Windows.
- `cargo deny check` (outil non installé) ; `cargo about`.

## 6. Notes d'intégration pour Track B

1. **Démarrage** : la fenêtre est créée invisible ; c'est bien `main.tsx` qui l'affiche (vérifié en direct). Le fond de fenêtre est réglé côté Rust selon le thème système.
2. **Canal PTY** : nominal en binaire (`ArrayBuffer` reçu tel quel par le `Channel` de `@tauri-apps/api`, vérifié sous WebKitGTK). Repli texte si l'application est lancée avec `CARTOUCHE_PTY_TEXT=1` (message JSON chaîne).
3. **Terminal dans l'interface réelle** : pendant l'essai sous Xvfb, un clic sur le bouton « Shell » de l'état vide puis sur celui de la barre « Nouveau : » n'a lancé aucun processus (aucun appel `pty_spawn` observé côté cœur), alors que `pty_spawn` appelé directement depuis une page de sonde fonctionne. Cause probable côté frontend (import paresseux de `@xterm/*`, WebGL sous Xvfb, ou événement de clic simulé par `xdotool`). À vérifier dans une vraie session Windows.
4. **URL des PDF** : `https://cartouche.localhost/pdf/<buildId>` sous Windows, `cartouche://localhost/pdf/<buildId>` ailleurs ; toujours utiliser `PdfDocumentRef.url`. Les deux derniers `buildId` sont servis ; `Range` renvoie 206.
5. **`compile_start { trigger: 'external' }`** renvoie `waitingQuiet` ; le cœur déclenche lui-même ces compilations sur écriture externe (CMP-10), le frontend n'a rien à faire.
6. **`ollama_start_server`** : en cas de dépassement des 20 s, la commande **réussit** avec l'état courant (`offline`) et le cœur émet une notification d'erreur contenant le chemin du journal de `ollama serve` (AI-02) ; `unavailable` si le binaire est absent.
7. **`app_notify_action`** : les actions de choix de racine ambiguë (`root-<n>`) sont exécutées par le cœur (`project://root-changed` suit).
8. **`ProjectInfo.outDir`** est relatif au **projet** (dossier de la racine + `compile.outDir`).
9. **Erreurs** : `IpcError.details` vaut `{ key }` pour `settings_set`, `{ diskHash, diskMtimeMs }` pour `conflict`, `{ line, column, char }` pour `encoding`.
10. **Exemples du contrat** : `cargo test -p cartouche --test ipc_contract` écrit `target/ipc-examples/*.json` et `index.json` (exemples, commandes, événements, correspondance événement vers type) ; `python3 scripts/check-ipc-examples.py` les vérifie avec le `tsc` du dépôt. Les trois réponses anonymes (`{ jobId }`, `{ pullId }`, `{ requestId }`) sont nommées `JobIdRes`, `PullIdRes`, `RequestIdRes` dans les exemples.
11. **Fichiers partagés non écrits** : `.github/workflows/ci.yml` et `release.yml`, `docs/ipc.md`, `docs/cahier_des_charges.md`, `LICENSE`, `.gitattributes` racine, `THIRD_PARTY_NOTICES.md`. Les jobs Rust attendus : `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (Linux, paquets `libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev`), `cargo test --workspace -- --include-ignored` (Windows avec TeX Live), puis `contract` = `cargo test -p cartouche --test ipc_contract` + `python3 scripts/check-ipc-examples.py`.
12. Aucune demande de modification du contrat n'a été nécessaire : `docs/contract_change_requests.md` n'a pas été créé.

## 7. Fichiers principaux

- `crates/texlog/src/{lib,model,tokenizer,filestack,rules,bib}.rs`, `crates/texlog/tests/{parse.rs,gen_fixtures.py,fixtures/}`
- `crates/texmeta/src/{lib,scan,magic,includes,outline,root}.rs`, `crates/texmeta/tests/{root,outline}.rs`
- `crates/synctex/src/{lib,model,reader,index,query}.rs`, `crates/synctex/tests/{queries.rs,gen_fixtures.py,fixtures/}`
- `src-tauri/src/` : `app.rs` (construction Tauri), `state.rs` (`Core`), `ipc/` (types, erreurs, événements, exemples, `commands/*.rs`), `files/`, `fs_watch/`, `project/`, `search/`, `settings/`, `proc/`, `tex_detect/`, `compile/`, `synctex_svc/`, `pty/`, `ollama/`, `chat_store/`, `sys/`, `metrics.rs`, `notify_center.rs`, `ext/`
- `src-tauri/tests/` : `ipc_contract.rs`, `fs_conflict.rs`, `project_compile.rs`, `pty_smoke.rs`, `ollama_mock.rs`, `compile_integration.rs`, `fixtures/projects/`
- `scripts/` : `gen-synctex-refs.ps1`, `gen-synctex-refs.py`, `check-ipc-examples.py` ; `deny.toml`
