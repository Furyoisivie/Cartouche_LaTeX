<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Cartouche, Phase 1 : diagnostic de l'existant

Date : 2026-11-11. Auteur : analyse Claude (Opus 4.8), sur le dépôt `cartouche` au commit `9140f8e`.
Portee : audit passif (niveau 1), aucune modification du code source. Toutes les affirmations renvoient a un fichier reellement present dans le depot.

---

## 0. Mise au point sur le perimetre (a lire en premier)

Le cahier de mission decrit une application qui :
- permet d'ecrire et de modifier du code quelconque dans l'IDE,
- se connecte a des modeles locaux (Ollama) ET a des modeles distants par API,
- interagit avec les modeles via un serveur MCP,
- execute du code genere par les modeles.

Le depot reel est **Cartouche, un IDE LaTeX** (editeur CodeMirror plus apercu PDF). Sur les quatre points ci-dessus :

| Capacite supposee par la mission | Etat reel dans le depot | Preuve |
|---|---|---|
| Editer du code quelconque | Specifique LaTeX (mode `stex`), pas un IDE generaliste | `src/editor/`, mode `@codemirror/legacy-modes` |
| Modeles locaux Ollama | Present et robuste | `src-tauri/src/ollama/` |
| Modeles distants par API | **Absent** : aucune abstraction de fournisseur, aucune cle API | grep `openai\|anthropic\|provider\|api_key` sur `src-tauri/src` : vide |
| Serveur MCP | **Absent** : seulement des traits d'extension et un argument qui repond « reserve a la v1 » | `src-tauri/src/ext/mod.rs`, `src-tauri/src/app.rs:51` |
| Execution de code genere | Non : l'assistant propose des diffs appliques a la main, et le terminal lance des commandes connues sous controle de confiance | `src/assistant/`, `src-tauri/src/pty/` |

Conclusion : l'infrastructure multi-agents d'audit demandee n'est pas un renforcement d'un existant, c'est **un nouveau sous-systeme** a poser sur une base LaTeX saine. Cela ne remet pas en cause la demande, mais cela change l'estimation d'effort et l'ordre des priorites (section 10). Je recommande de traiter la mission en deux volets distincts :
- Volet A : durcir et completer ce qui existe (stabilite, securite, Windows, observabilite).
- Volet B : construire la couche multi-agents et la base de connaissances, par paliers, en reutilisant les points d'extension deja prevus.

---

## 1. Architecture actuelle (constatee)

Application de bureau **Tauri 2** : coeur **Rust** (`src-tauri/`, environ 23 400 lignes) et frontend **SolidJS + TypeScript** (`src/`, environ 15 300 lignes). Trois bibliotheques Rust pures et testables seules dans `crates/` : `texlog` (parseur de journal), `synctex` (index SyncTeX natif), `texmeta` (analyse des sources).

### 1.1 Coeur Rust, modules principaux
- `ipc/` : contrat unique front/coeur. Une seule liste source (`ipc/mod.rs`) genere a la fois la table des commandes et le `generate_handler!`. Types dans `ipc/types.ts` cote front verifies contre des exemples Rust.
- `compile/` : orchestration de la compilation (recettes latexmk, orchestrateur direct sans Perl, file d'attente a une place, debounce, annulation d'arbre de processus, cache PDF, parsing des diagnostics).
- `pty/` : sessions terminal via `portable-pty`, profils (PowerShell, cmd, Ollama, Claude Code, Codex), service et premier plan.
- `proc/` : resolution d'executables et spawn (avec `process-wrap`, job objects, kill-on-drop).
- `ollama/` : client HTTP (`reqwest` rustls), serveur local detecte, sondage de modeles, chat en flux, embeddings, telechargement de modeles, tout annulable.
- `project/` : ouverture de projet, document racine, sources, **modele de confiance** (`trust.rs`), espace de travail (`workspace.rs`).
- `files/` : lecture/ecriture, ecriture atomique (`atomic.rs`), ecriture conditionnelle par hash contre les ecrasements (`selfwrites.rs`), encodages.
- `fs_watch/` : surveillance de fichiers debouncee.
- `tex_detect/` : detection TeX Live / MiKTeX / Tectonic, par OS (`windows.rs`, `unix.rs`).
- `settings/` : schema, store, raccourcis.
- `sys/` : materiel (VRAM par DXGI), clavier, alimentation.
- `ext/` : **points d'extension v1/v2** : `EditorContextSource` et `CompileApi` (implementes), `AgentHost` et `EditProposalBroker` (traits seuls, non branches).

### 1.2 Frontend SolidJS
Decoupage par surface : `editor/` (CodeMirror, diff), `pdf/` (PDF.js, regles, SyncTeX), `terminal/` (xterm), `assistant/` (chat Ollama), `sidebar/`, `bottom/` (terminal, problemes, journal), `palette/`, `settings/`, `onboarding/`, `keyboard/` (profils TeXstudio et VS Code, AZERTY), `state/`, `ipc/`.

### 1.3 Ce qui est teste et outille
- Tests Rust : 197 passes, 5 ignores (dont des tests TeX Live reels) au dernier run verifie.
- Tests front : 78 (Vitest).
- Qualite : `cargo clippy -D warnings` propre, `tsc --noEmit` propre, `cargo-deny` configure (`deny.toml`).
- CI : `.github/workflows/ci.yml` (ubuntu + windows), `e2e-windows.yml` facultatif.

---

## 2. Points forts

1. **Separation coeur/IHM nette** et contrat IPC unique genere depuis une seule source : peu de risque de derive entre Rust et TypeScript.
2. **Gestion des erreurs disciplinee** cote coeur : zero `unwrap()`/`expect()`/`panic!` sur les chemins de commandes IPC (`grep` sur `ipc/commands` : 0). Les erreurs remontent en `IpcError` typees.
3. **Annulation et timeouts partout dans la couche reseau IA** : `CancellationToken` sur chat, pull, sondage ; timeouts explicites (`ollama/client.rs`). Resistance aux indisponibilites de modele deja prevue.
4. **Securite des ecritures** : ecriture atomique et ecriture conditionnelle par hash, qui empeche l'editeur d'ecraser un fichier qu'un agent vient de modifier (`files/atomic.rs`, `files/selfwrites.rs`).
5. **Modele de confiance de projet deja present** (`project/trust.rs`), avec le mode restreint durci lors de la revue (un projet hostile ne lance rien a l'ouverture : `src-tauri/tests/hostile_project.rs`).
6. **Bibliotheques pures isolees et testables** (`crates/`) : parseur de log fuzze, SyncTeX compare au binaire reel.
7. **Points d'extension pour agents deja dessines** (`ext/`) : le branchement d'une couche agent ne demande pas de refonte.

---

## 3. Faiblesses

1. **Couche IA mono-fournisseur** : seul Ollama existe. Aucune abstraction `Provider` pour brancher un modele distant ou un endpoint compatible OpenAI, alors que la mission l'exige. C'est le premier manque structurant.
2. **Pas de serveur MCP reel** : `ext/agents.rs` et `ext/edits.rs` ne sont que des traits. L'IDE ne peut donc pas exposer ses outils (compiler, lire la selection, remonter les erreurs) a un agent externe.
3. **Pas de base de connaissances** : aucune dependance de stockage vectoriel ou plein texte (`sqlite`, `rusqlite`, `lancedb`, `tantivy`, `sqlite-vec`, `fastembed` absents de `Cargo.lock`). Le RAG decrit dans la mission est entierement a construire.
4. **Observabilite structuree mince** : dependance a `tracing` et au plugin de log, mais aucun `tracing_subscriber`/`EnvFilter`/`instrument` cable (`grep` vide). Insuffisant pour tracer des agents concurrents.
5. **Code Windows jamais compile ici** : la cible `x86_64-pc-windows-msvc` n'est pas installable dans l'environnement (proxy refuse `static.rust-lang.org`). Tout `cfg(windows)` (ReplaceFileW, DXGI, job objects, ConPTY) n'est valide que par relecture, pas par `cargo check`.
6. **Dette mineure non traitee** : items M-1 a M-9, M-12 du rapport de revue (hors perimetre de la passe de correction), dont `.gitattributes` racine manquant (M-12).

---

## 4. Risques de securite

Scan deterministe execute (`cargo deny check advisories bans`) :
- **bans : ok** (aucune dependance interdite ou dupliquee problematique).
- **advisories : FAILED**, sur un seul point :
  - `RUSTSEC-2026-0372` : `zvariant_derive 5.15.1` **non maintenu** (unmaintained, pas une faille exploitable). Il arrive transitivement par `zbus` depuis `tauri-plugin-opener` et `tauri-plugin-single-instance`. `zbus` est la liaison D-Bus, **Linux uniquement** : sur la cible Windows, cette chaine n'est pas utilisee. Pas de correctif amont disponible. Risque reel : faible. Action : tracer l'avis, attendre la montee de `tauri-plugin-opener` vers un `zbus` 6.x, ne pas bloquer la diffusion.

Revue de surface d'attaque (deja auditee et corrigee en grande partie lors de la revue independante) :
- **Execution de commande a l'ouverture d'un projet** : corrige (B-1/B-2). Le coeur refuse tout `argsOverride` hors profils connus et ignore `compile.extraArgs`/`shellEscape`/`compileOnOpen` d'un projet non approuve. A re-tester des que la couche agent elargira la surface.
- **Injection via le nom du document racine** commencant par `-` : corrige (I-3, passe en `./<nom>`).
- **Chemins Windows longs et prefixe `\\?\`** : corrige (I-2), a confirmer sous Windows.
- **Ouverture d'URL/chemin externe** : restreinte a `http(s)` (I-1), via une commande coeur dediee.

Risques a surveiller specifiquement pour le volet multi-agents (section 9) :
- un agent qui pilote le terminal ou la compilation **elargit la surface** patiemment refermee : toute commande agent doit repasser par le modele de confiance, jamais le contourner.
- fuite de code vers un modele distant : des qu'un fournisseur distant existe, le contenu envoye doit etre explicite et consenti.
- injection de prompt via le contenu d'un projet ouvert (un fichier `.tex` ou un `README` peut contenir des instructions) : a cloisonner.

`cargo-audit` etait en cours d'installation ; `cargo-deny` couvre la meme base RustSec et fait foi ici.

---

## 5. Problemes de stabilite

Aucun defaut de stabilite bloquant constate sur le code Linux. Points de vigilance :
1. **Promesse rejetee memorisee** cote front pour l'hote xterm : apres un echec d'import, le terminal restait inutilisable jusqu'au redemarrage. Corrige lors de l'integration, mais la robustesse repose sur une reecriture textuelle fragile du bundle (`scripts/freeze-prototype-compat.mjs`) qu'une montee de dependance peut recasser sans que le controle le voie. A garder sous surveillance.
2. **Concurrence** : l'etat partage utilise `parking_lot` et des `CancellationToken`. Pas de deadlock repere a la relecture, mais aucun test de charge multi-tache n'existe. Le volet agents introduira de la concurrence reelle (plusieurs agents en parallele) : il faudra des tests de contention avant de l'activer.
3. **Validation Windows en attente** : ConPTY, job objects et DXGI ne sont confirmes que par la CI Windows, qui n'a pas encore tourne sur une vraie machine.

---

## 6. Dependances a surveiller

- `tauri` `=2.12.5` et les plugins `=2.x` epingles : bon pour la reproductibilite, mais a mettre a jour volontairement (securite amont).
- `zbus`/`zvariant` (Linux) : avis unmaintained ci-dessus.
- `reqwest 0.13` en rustls (pas d'OpenSSL systeme) : sain.
- `portable-pty 0.9`, `process-wrap 10` : coeur de la surface terminal/process, a suivre de pres (securite).
- `tauri-plugin-prevent-default`, `tauri-plugin-snap-layout` : specifiques Windows, peu maintenus, a retester a chaque montee de Tauri.
- 588 crates transitives : volumineux mais normal pour Tauri ; `cargo-deny` et (une fois installe) `cargo-audit` en CI suffisent a le tenir.

---

## 7. Possibilites d'amelioration (hors multi-agents)

1. Cabler un `tracing_subscriber` avec filtres par module et export JSON, prealable a toute observabilite d'agents.
2. Ajouter `cargo-audit` (ou `cargo deny check advisories`) et `cargo deny check licenses` en CI bloquante.
3. Introduire une abstraction `Provider` (local Ollama, endpoint compatible OpenAI) avant d'ajouter le moindre fournisseur distant : c'est la fondation commune du volet IA.
4. Rendre deterministe la compatibilite `freezePrototype`/xterm (remplacer la reecriture textuelle par une transformation AST, deja partiellement faite, et afficher l'echec au lieu de le memoriser).
5. Traiter la dette M-1 a M-9/M-12.

---

## 8. Architecture multi-agents recommandee

Principe directeur, conforme a tes exigences de qualite (section 8 de la mission) : **les verifications sont faites par des outils deterministes ; les LLM servent au raisonnement et aux recommandations, jamais de preuve.** Aucun agent n'applique de modification sans validation par un test reproductible et sans accord humain pour les points sensibles.

### 8.1 Ou cela vit
Deux options, je recommande la premiere pour demarrer :

- **Option 1 (recommandee) : infrastructure d'audit externe au binaire**, sous forme d'un harnais (scripts + orchestrateur) qui tourne sur le depot et pilote des modeles via l'abstraction `Provider`. Avantage : n'alourdit pas l'IDE livre a l'utilisateur, n'introduit aucun risque dans le binaire distribue, et reutilise la CI. C'est exactement le mode de travail multi-agents qui a deja produit cet IDE.
- **Option 2 : agents embarques dans l'IDE** (self-audit a la demande). Plus ambitieux, plus risque (surface, ressources machine), a envisager seulement apres l'option 1, en se branchant sur `ext/AgentHost`.

### 8.2 Agents (conformes a ta liste, regroupes par nature d'outil)
- **Agents deterministes d'abord** : chaque agent de la mission s'appuie d'abord sur un outil qui ne ment pas.
  - Stabilite/Fiabilite : `cargo test`, `cargo clippy`, tests de contention a ecrire, `tokio-console` en option.
  - Securite : `cargo audit`, `cargo deny`, `clippy`, et en complement Semgrep et OSV-Scanner (a valider, voir risques).
  - Debug/Qualite : compilateur, `clippy`, couverture, tests cibles.
  - Performance : benchmarks (`criterion`), mesures CPU/RAM, pas d'optimisation sans mesure.
  - Recherche dependances/ecosysteme : collecte documentaire structuree (14 champs par bibliotheque) vers la base de connaissances.
  - Architecture IA/Prompt : routage petit modele local / gros modele, verification des reponses.
- **Role du LLM par agent** : lire les sorties des outils, les expliquer, proposer un correctif minimal justifie, estimer un niveau de confiance.

### 8.3 Orchestrateur (superviseur)
- Distribue les taches, choisit les agents, gere les priorites, collecte les rapports.
- **Detecte les contradictions** entre agents et demande une seconde analyse en cas d'incertitude.
- N'accepte jamais une correction au seul motif qu'un agent la recommande : passage obligatoire par une **validation technique independante** (un test, un outil), comme la revue independante qui a tourne sur cet IDE.
- Produit un rapport global trace.

### 8.4 Base de connaissances
- Arborescence `knowledge_base/` telle que tu la proposes (rust/ai/frameworks/dependencies/security/architecture/benchmarks/references/metadata).
- Chaque document porte des metadonnees : source, date de recuperation, date de verification, version logicielle de reference, licence, fiabilite, statut de validite.
- Stockage : **SQLite** (FTS5 pour le plein texte) plus **sqlite-vec** pour les embeddings, un seul fichier, pas de service a lancer, mise a jour incrementale sans reindexation complete. Embeddings via Ollama (`nomic-embed-text`) pour rester independant du fournisseur.
- Exposee de facon uniforme : aux agents, au moteur de suggestions de l'IDE, et (plus tard) a un modele distant, par la meme interface de requete.

### 8.5 Niveaux d'audit (tes niveaux 1 a 5)
Palier par palier : 1 passif, 2 approfondi multi-agents, 3 correction proposee, 4 correction appliquee puis tests de non-regression, 5 surveillance continue en CI. Chaque modification : sauvegarde avant, retour arriere possible (git), historique, comparaison avant/apres, rapport de tests, validation humaine pour le sensible. Aucun agent n'execute librement de commande systeme, ne supprime de fichier, ne touche a un secret ni ne transmet le code a un service externe sans autorisation explicite.

---

## 9. Plan d'implementation priorise

Ordre pense pour livrer de la valeur tot, sans rien casser, et pour que chaque palier soit verifiable.

### Palier 0 (prealables, faible risque, forte valeur)
- P0.1 Cabler `tracing_subscriber` (filtres par module, sortie JSON optionnelle). Difficulte : faible. Dependance : `tracing-subscriber`.
- P0.2 Ajouter `cargo audit` et `cargo deny check licenses/advisories` en CI bloquante. Difficulte : faible.
- P0.3 Valider le code Windows sur la CI Windows reelle (premier `cargo check`/clippy/test sur `cfg(windows)`). Difficulte : faible, mais **bloquant** pour la suite Windows. Risque : revele probablement quelques erreurs de compilation Windows.

### Palier 1 (fondation IA, risque modere)
- P1.1 Abstraction `Provider` (trait commun) avec implementation Ollama existante derriere, plus un endpoint compatible OpenAI. Difficulte : moyenne. Dependances : aucune nouvelle majeure. Risque : toucher a `ollama/` sans regresser le chat ; mitige par les 78 tests front et les tests Rust.
- P1.2 Gestion du consentement d'envoi de contexte a un modele distant (quoi part, confirme). Difficulte : moyenne.

### Palier 2 (base de connaissances, risque modere)
- P2.1 Schema SQLite + FTS5 + sqlite-vec, metadonnees par document, interface de requete unique. Dependances : `rusqlite`, `sqlite-vec`. Difficulte : moyenne.
- P2.2 Ingestion : `.cwl`, docs de paquets, `.sty` de l'utilisateur (dont `iker.sty`). Difficulte : moyenne.
- P2.3 Embeddings via Ollama. Risque : qualite variable selon le modele ; mesurable.

### Palier 3 (harnais multi-agents externe, risque modere)
- P3.1 Orchestrateur + agents deterministes (securite, qualite, perf) sur le depot, rapports traces. Difficulte : moyenne. Risque principal : faux positifs LLM ; mitige par la regle « outil deterministe d'abord, LLM pour le raisonnement » et la validation independante.
- P3.2 Niveaux 1 a 3 (audit et proposition), sans application automatique.

### Palier 4 (serveur MCP, risque plus eleve)
- P4.1 Implementer `ext/AgentHost` et un serveur MCP exposant des outils surs (compiler, lire selection, lister erreurs, interroger la base de connaissances) en lecture d'abord. Dependance : `rmcp`. Difficulte : elevee. Risque : surface d'attaque ; chaque outil repasse par le modele de confiance.
- P4.2 Niveaux 4 et 5 (application controlee et surveillance continue), avec validation humaine obligatoire pour le sensible.

### Difficultes techniques transverses
- Le code Windows ne se valide qu'en CI Windows : tout palier qui y touche depend de P0.3.
- Les ressources machine : plafonner CPU/RAM des agents locaux (ta demande), sinon un gros modele local sature un portable. A mesurer au palier 3.
- Independance vis-a-vis du fournisseur : l'abstraction `Provider` (P1.1) est le verrou qui l'assure ; tout le reste s'y branche.

---

## 10. Limites et points necessitant une intervention humaine

- La validation du code `cfg(windows)` exige une machine Windows (CI ou ton PC) : je ne peux pas la faire ici.
- Semgrep et OSV-Scanner sont a installer et a valider (reseau du bac a sable restreint) ; `cargo-deny`/`cargo-audit` sont deja operationnels et suffisent pour demarrer.
- Le choix entre infrastructure d'audit externe (recommandee) et agents embarques est une decision de produit qui t'appartient.
- Aucune des corrections proposees ici n'a ete appliquee : ce document est un diagnostic de niveau 1, conformement a ta consigne.
