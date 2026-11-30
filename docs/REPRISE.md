<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Reprise de la session Cartouche (mémoire)

Document écrit le 2026-11-11 pour reprendre le projet sur une autre machine,
**mis à jour le 2026-11-30** (Palier 3 complet, fiches dépendances).

Dernier commit de code : `64ccd20` (Palier 3 tranches E à I, livré par Gemini).

Dépôt : <https://github.com/Furyoisivie/Cartouche_LaTeX>. Branches `main` et
`master` alignées (on pousse `main` puis `git push origin main:master`).

### Journal de la session du 2026-11-30

| Commit | Contenu |
|---|---|
| `64ccd20` | Palier 3 tranches E à I (Gemini) : agent performance, client Ollama N2, contradictions, vérification N3 en worktree, traces |
| `52b8093` | 49 fiches `knowledge_base/dependencies/*.md`, une par dépendance directe. L'agent dépendances avec `--kb` ne signale plus que les 2 Info transitifs connus |
| (ce commit) | Sécurité : `url` 2.5.9 (RUSTSEC-2026-0592) et `cookie` 0.18.3 (RUSTSEC-2026-0594), transitifs via `reqwest`/`tauri`, publiés après le dernier run vert ; ils faisaient échouer `cargo deny` sur `64ccd20`. NOTICES régénérées |

### Journal de la session du 2026-11-12 (matin)

| Commit | Contenu |
|---|---|
| `0f0ae60` | CI : libérer l'espace disque sur `ubuntu-latest` (`jlumbroso/free-disk-space`), réparait le panic « No space left on device » pendant `cargo test` |
| `6c6e8f7` | Qualité : aligner `sha2` (→ 0.10, celle imposée en transitif par `tauri-codegen`/`wry`), `tracing` et `tracing-subscriber` via `[workspace.dependencies]`. Élimine 2 Warning + 1 Info de l'agent dépendances |
| `1beff0c` | CI : installer `cargo-deny` avant `cargo test` via `taiki-e/install-action@v2` (test `#[ignore]` sous `--include-ignored` exigeait l'outil dans le PATH) |
| `9e0eae1` | CI : régénérer NOTICES suite au changement de dépendances, remplacer `EmbarkStudios/cargo-deny-action@v2` (Docker fragile) par `cargo deny check` direct |

### Journal de la session du 2026-11-11 (soir)

| Commit | Contenu |
|---|---|
| `d8d3c8f` | CI : `cargo fmt --all` (19 fichiers jamais formatés, CI rouge depuis le Palier 2) |
| `4b9bb52` | Palier 3 tranche C : agent qualité + parseur cargo-deny 0.20 |
| `773cd16` | Sécurité : `rusqlite` 0.37 → 0.42 (RUSTSEC-2026-0459, SQLite embarqué) |
| `f681f97` | CI : import `Command` inutilisé hors Windows (`provider_real.rs`) |
| `3da93d4` | CI : `texlive-xetex` + `texlive-latex-extra` pour les tests TeX réels Linux |
| `e3f90b2` | Palier 3 tranche D : agent dépendances (`cargo metadata` + fiches kb) |

Machine actuelle : `cargo-deny` 0.20.2 installé (binaire sous `%TEMP%\cargo-deny-0.20.2-...`,
pas dans le PATH permanent), `npm ci` fait, MiKTeX présent (les tests TeX
`--include-ignored` passent en local). Clé Anthropic **pas encore** recollée,
`nomic-embed-text` **pas encore** pullé.

---

## État par palier

### Palier 0 : prérequis — clos

- P0.1 observabilité tracing : fait (commit historique, antérieur à la
  session).
- P0.2 CI de sécurité cargo-deny : fait (idem).
- P0.3 validation Windows : **clos avec correctif en cours de session**.
  Le binaire crashait au démarrage (panic `PluginInitialization("log",
  "attempted to set a logger after the logging system was already
  initialized")`). Cause : `tracing-subscriber` activait la feature
  `tracing-log` par défaut, qui installait un `LogTracer` avant que
  `tauri-plugin-log` pose son propre logger. Correctif `19755a7` :
  `tracing-subscriber = { default-features = false, features = [...] }`.
  Depuis `6c6e8f7`, le drapeau est dans `[workspace.dependencies]` du
  `Cargo.toml` racine — un seul endroit à surveiller. **Ne jamais retirer**
  `default-features = false` sur cette ligne sans retester le boot release
  de l'app (`scripts/smoke-release.ps1`).
- **Test de fumée release Windows** ajouté à la CI dans `eea0736` : le
  job `windows-latest` lance `cartouche.exe` 15 secondes et échoue si le
  processus meurt avant la fin. Script `scripts/smoke-release.ps1`.

### Palier 1 : abstraction fournisseur — clos (une validation en suspens)

- 1a (couche) et 1b (branchement IPC) : commités avant la session,
  rapport dans `docs/audit/palier1_rapport.md`.
- 1c (assistant de connexion fournisseur) : livré ce soir, commit
  `10169c1`. Deux cartes OpenAI et Anthropic dans Réglages →
  Fournisseurs. Pas de vrai OAuth (ni OpenAI ni Anthropic ne l'exposent
  pour l'API côté tiers) ; le parcours est bouton → page web du
  fournisseur → coller la clé → test → stockage keyring. Spec dans
  `docs/audit/palier1c_spec.md`.
- Validation P1 réelle : rapport `docs/audit/palier1_p1_validation.md`.
  - P1-1 Credential Manager : validé par test automatisé (passe).
  - P1-2 Ollama local : validé par test automatisé (`qwen3.5:4b`,
    `/api/chat` → done:true).
  - P1-3 OpenAI : **non validé en vrai**. Le parcours UI 1c est prêt,
    il suffit de cliquer « Connecter OpenAI » dans l'app.
  - P1-4 Anthropic : validé en vrai via l'UI 1c (clé stockée dans le
    Credential Manager, test provider_models OK).

### Palier 2 : base de connaissances — complet mais **déconnectée du chat**

Spec : `docs/audit/palier2_spec.md`. Six tranches livrées (A à F) :

- A (`7a977e7`) : crate `crates/kb` nue. `kb::Kb` avec FTS5, ingest
  idempotent sur `(source_kind, source_path, content_hash)`, forget,
  stats. Normalisation UTF-8 LF, BOM retiré.
- B (`97a391d`) : sqlite-vec en static via la crate `sqlite-vec`
  (aucune DLL à distribuer), `EMBEDDING_DIM = 768`, `search_vec`,
  `search_hybrid` par Reciprocal Rank Fusion k=60.
- C (`7032ec7`) : scanners `ingest_cwl_folder`, `ingest_sty_folder`,
  `ingest_package_docs`, `ingest_dependencies_folder`. Parser YAML
  front-matter minimal (`split_front_matter`).
- D (`bf07795`) : commandes IPC `kb_search`, `kb_ingest_folder`,
  `kb_stats`. Service `KbService` dans `src-tauri/src/kb/`. Contrat
  passé à 73 commandes.
- E (`cfa88e4`) : embeddings via Ollama (`/api/embed`), `kb_embed_pending`
  (contrat à 74), hybride vraiment hybride, dégradation douce si
  Ollama absent. Modèle attendu : `nomic-embed-text`.
- F (`972e721`) : UI Réglages → Base de connaissances
  (`src/settings/KnowledgeBaseSection.tsx`). Stats, ingestion dossier
  par file picker, recherche FTS5/hybride, bouton « Enrichir les
  embeddings ».

**Diagnostic du 2026-11-12** : le socle technique est complet (FTS5 +
sqlite-vec + embeddings Ollama + RRF hybride k=60), mais `kb_search` **n'est
appelé que depuis la page Réglages** et depuis l'agent dépendances. Le chip
« Base de connaissances » dans `Composer.tsx:154` est grisé avec la mention
« Disponible en v1 ». **Le chat utilisateur ne bénéficie donc pas du tout
du contenu ingéré.** C'est le trou J1 à combler (voir « Pour continuer »
plus bas).

**Reste à valider en vrai** (non bloquant) :
1. `ollama pull nomic-embed-text` (≈ 274 Mo) puis `cargo test -p kb`
   et un essai dans `tauri dev` pour voir le mode hybride utiliser un
   vrai vecteur.
2. Ingérer un vrai dossier TeX (ex: `C:\texlive\2026\texmf-dist\doc\latex\tikz\cwl`)
   via le bouton « Ingérer un dossier ».

### Palier 3 : harnais multi-agents externe — complet (A à I livrés)

Spec : `docs/audit/palier3_spec.md`. Règles d'or rappelées :

1. **Outil déterministe d'abord** (cargo audit/deny, clippy, tests,
   criterion, KB). LLM pour expliquer, pas pour remplacer.
2. **Aucune correction sans vérification technique indépendante**.
3. **Niveaux 1 à 3 seulement** (N4/N5 → Palier 4).

Ce qui est fait :

- **Tranche A** (`382a128`) : crate workspace `audit/` avec binaire
  `cartouche-audit`. Trait `Agent`, types (`Finding`, `Proposal`,
  `Verification`...), `Orchestrator` qui lance en parallèle via
  `std::thread::scope` et détecte les contradictions au N2, écriture
  `run.json` + `report.md`, dossier de trace horodaté
  `.audit/<YYYY-MM-DDTHH-MM-SSZ>/` (ajouté à `.gitignore`), agent
  `echo` de démonstration. 4 tests.
- **Tranche B** (`aee87f5`) : module `runner` avec liste blanche de
  commandes (`cargo` seulement), archivage stdout/stderr dans
  `trace_dir/tools/<agent>/`. Agent `security` qui wrappe
  `cargo deny check`, parse les `error[CODE]:`/`warning[CODE]:` en
  `Finding`, dégrade proprement si cargo-deny est absent (comme sur
  la machine courante). 1 test déterministe + 1 test `#[ignore]`.
  Parseur revu en tranche C pour cargo-deny 0.20 (`error[vulnerability]`
  + bloc `ID:`/`Solution:`) : l'id du finding est l'ID RUSTSEC.
- **Tranche C** (`4b9bb52`) : agent `quality` (`audit/src/agents/quality.rs`).
  Reproduit les trois premières étapes bloquantes de la CI :
  `cargo fmt --all --check` (un finding par fichier), `cargo clippy
  --workspace --all-targets --keep-going --message-format=json` (un
  finding localisé par diagnostic, dédupliqué, + un finding `Error` de
  synthèse s'il reste des avertissements, la CI étant en `-D warnings`),
  `cargo test --workspace --exclude cartouche-audit --no-fail-fast`
  (échecs consolidés par cible). `cartouche-audit` est exclu des tests
  car Windows verrouille `cartouche-audit.exe` pendant l'audit.
- **Tranche D** (`e3f90b2`) : agent `dependencies` (`audit/src/agents/dependencies.rs`).
  Source `cargo metadata --format-version 1` (JSON, graphe résolu) plutôt
  que `cargo tree`. Périmètre : dépendances directes (normales + build)
  des membres du workspace. Toujours : contraintes divergentes entre
  membres (Warning), dépendance directe en plusieurs versions (Info).
  Avec `--kb <base.sqlite>` : crates sans fiche (consolidé), licence
  divergente, `version_pinned` obsolète, `decision: rejeté` mais utilisée,
  champs obligatoires manquants, fiches orphelines. Une base absente n'est
  jamais créée. Nouvelle API `kb::Kb::meta_by_source_kind`.
  **Fiches** : `knowledge_base/dependencies/<crate>.md`, une par dépendance
  directe (49 au 2026-11-30), les 15 champs de `REQUIRED_FIELDS`.
  `version_pinned` = version du `Cargo.lock`, `last_release_at` = dernière
  version stable sur crates.io au moment de la rédaction. Après une montée
  de version, l'agent signale `dependencies/sheet/version` : corriger
  `version_pinned` à la main. Nouvelle dépendance directe → nouvelle fiche
  (sinon `dependencies/sheet/missing`).
- **Tranche E** : agent `performance` (`audit/src/agents/performance.rs`).
  Détecte les cibles `bench` via `cargo metadata --no-deps`, saute
  proprement (`performance/bench/none`, Info) s'il n'y en a pas, sinon
  lance `cargo bench --workspace --no-run` puis `cargo bench --workspace`,
  parse les sorties Criterion et libtest et signale toute régression > 15 %
  par rapport au run précédent dans `.audit/`. Alias CLI `perf` (et `deps`).
- **Tranche F** : client Ollama minimal (`audit/src/llm.rs`), HTTP/1.1 sur
  `std::net::TcpStream` (zéro nouvelle dépendance), **loopback uniquement**
  (`127.0.0.1`, `localhost`, `[::1]`), support `Content-Length` + `chunked`,
  dégradation douce si Ollama est absent ou en erreur. Variable
  `CARTOUCHE_AUDIT_MODEL` (défaut `llama3.2`). Branché sur `refine_level_2`
  des agents `security`, `quality`, `dependencies` et `performance`.
- **Tranche G** : détection de contradictions renforcée dans
  `audit/src/orchestrator.rs`. Findings de sévérités opposées (`Info` vs
  `Error`/`Critical`) sur la même localisation (chemins normalisés, ordre
  déterministe) + détection des chevauchements de plages de lignes entre
  diffs unifiés de `Proposal` au N3.
- **Tranche H** : vérification indépendante au N3 (`audit/src/verify.rs`).
  Chaque `Proposal` est évaluée dans un worktree Git temporaire détaché
  (`TempWorktree` RAII nettoyé via `git worktree remove --force` + `prune`)
  après `git apply`, puis `CommandExit` (soumis à la liste blanche
  `runner::run`) ou `AgentCrossCheck`. Marque `verified: true|false` et
  renseigne `rejection_reason` en cas de rejet. Le dépôt de travail n'est
  jamais modifié.
- **Tranche I** : traces structurées (`schemaVersion`, `repo`, `startedAt`,
  `finishedAt` sur `AuditResult`, `startedAt` sur `AgentReport`), affichage
  des motifs de rejet et blocs `diff` dans `report.md`, lien `.audit/latest`
  (avec repli gracieux `.audit/latest.txt` sur Windows sans privilège
  symlink).

Findings réels sur le dépôt **au 2026-11-12 (après alignement workspace)** :
- 2 Info transitifs restants : `parking_lot` (0.12/0.13) et `thiserror`
  (1/2) en double dans le graphe. Tirés par `reqwest`/`hyper`/`tokio` et
  non réparables depuis le workspace.
- Les 2 Warning précédents (`sha2`/`tracing` contrainte divergente) et
  l'Info `sha2` 0.10/0.11 ont disparu grâce au commit `6c6e8f7`.

Agents disponibles : `echo`, `security`, `quality`, `dependencies`,
`performance` (alias CLI `deps`, `perf`). Tests du crate :
`cargo test -p cartouche-audit` (23 unitaires + 12 intégration, dont 1
`#[ignore]` nécessitant `cargo-deny`).

### Palier 4 : serveur MCP + ext/AgentHost + niveaux 4-5 — à venir

- **Rien n'est fait.** Spec à rédiger (`docs/audit/palier4_spec.md`).
- Dépendance crate : `rmcp` (Rust MCP SDK).
- Outils MCP sûrs à exposer (lecture d'abord) : `cartouche_compile`,
  `cartouche_selection`, `cartouche_errors`, `kb_query` (wrapping de la
  commande IPC existante). Chaque outil passe par le modèle de confiance
  (`project/trust.rs`).
- Palier 4 attend que le Palier 3 livre au moins les agents déterministes
  (C, D, F) pour avoir du contenu à exposer.

### Audit LLM/RAG du 2026-11-12 (non commité, informel)

Diagnostic de l'intégration des modèles locaux dans l'IDE :

- **System prompt** : `src/assistant/prompts.ts:8-15`, `SYSTEM_PROMPT`
  statique, `PROMPT_VERSION = 1`. Injecté en `[0]` de `buildMessages`,
  jamais tronqué. **Pas d'adaptation** (langage, niveau utilisateur,
  modèle Ollama).
- **Contexte IDE dynamique** : `src/assistant/context.ts` collecte
  fichier actif + sélection + erreurs + préambule + `@fichier`. Troncature
  autour du curseur pour tenir dans `num_ctx`. **Bien pensé, opérationnel.**
- **Mémoire persistante** : historique JSONL dans `.cartouche/chats/<id>.jsonl`
  (chat_store), prefs dans `settings.json`, clés API via keyring OS. **Pas
  de mémoire sémantique** : chaque conversation repart de zéro, pas de
  synthèse de décisions techniques inter-session.
- **RAG** : socle complet (FTS5 + sqlite-vec + nomic-embed-text + RRF
  hybride), mais `kb_search` n'est appelé que depuis l'UI Réglages. Pas
  de chunking (1 fichier = 1 document), pas de filtre par projet, pas
  d'auto-embedding à l'ingestion, pas de protection prompt injection
  côté contenu ingéré.

**Lacunes priorisées** (du plus utile au moins bloquant) :
1. **J1 — Brancher la KB au chat.** Lacune L1 + L8 de l'audit. Impact
   utilisateur maximum, ~1 jour. *Prochaine étape.*
2. **J4 — Filtre par projet** sur `kb_search`. ~1 jour. Prérequis pour
   que J1 ne mélange pas deux projets TeX différents.
3. **J2 — Chunking** des documents ingérés. ~2-3 jours. Débloque les
   gros fichiers `.tex`.
4. **J6 — Prompt injection** : enveloppe `<kb_result trusted="false">` +
   ligne dans `SYSTEM_PROMPT`.
5. **J5 — Mémoire sémantique** de projet (résumés de conversation ingérés
   comme `source_kind="conversation_memory"`).
6. **J3, J7, J8** : ingestion auto du projet + watcher, adaptation prompt,
   rerank cross-encoder (optionnel).

---

## Dette et points d'attention

### CI : désormais verte (premier run complet au 2026-11-12)

Run `43230951290` sur `9e0eae1` : Linux ✓ (23/23), Windows ✓ (22/22).
Tout l'historique précédent était rouge ou annulé — chaque échec masquait
l'étape suivante. Les quatre commits de fix CI du 2026-11-12 ont résolu
quatre problèmes distincts qui s'empilaient :

| Problème | Correctif | Commit |
|---|---|---|
| « No space left on device » pendant `cargo test` | `jlumbroso/free-disk-space` en tête du job Linux (tool-cache: false pour garder Rust/Node) | `0f0ae60` |
| Test `real_cargo_deny_on_current_repo` panique sur `tool_outputs vide` sous `--include-ignored` | installer cargo-deny via `taiki-e/install-action` avant `cargo test` | `1beff0c` |
| `gen-notices.mjs --check` échoue (THIRD_PARTY_NOTICES obsolète après l'alignement sha2/tracing) | régénérer et commiter | `9e0eae1` |
| `EmbarkStudios/cargo-deny-action@v2` plante sur `docker: pull access denied for d0599d` (image Docker perdue pendant 20 min de `cargo test`) | remplacer par `run: cargo deny check` direct, le binaire est déjà posé par `taiki-e/install-action` | `9e0eae1` |

**À savoir** :
- C'est le job **Linux** qui exécute les tests TeX réels
  (`cargo test --workspace -- --include-ignored --skip perf_`). Le job
  Windows n'a pas de TeX ; il fait clippy, tests, build NSIS et la fumée
  release.
- `ubuntu-latest` est désormais **ubuntu-26.04**. Les actions
  `checkout@v4` / `setup-node@v4` tournent sur Node 20 déprécié (forcé
  en Node 24) : avertissement, pas bloquant, à mettre à jour un jour.
- **Règle** : pousser, puis **attendre la fin du run** avant de pousser
  autre chose. Le workflow a `concurrency.cancel-in-progress: true`, un
  push rapide annule le précédent.
- Avant chaque push, `cargo run -p cartouche-audit -- --only
  quality,security,dependencies` reproduit fmt, clippy, tests du
  workspace et cargo-deny en local (≈ 1 à 3 min une fois compilé).

### Alignement workspace.dependencies (commit `6c6e8f7`)

Trois crates clés passent par `[workspace.dependencies]` dans `Cargo.toml`
racine :

- **`sha2 = "0.10.9"`** (pas 0.11.x) : `tauri-codegen` et `wry` imposent
  0.10 en transitif, aligner dessus élimine le doublon. API `Sha256::digest`
  identique entre 0.10 et 0.11.
- **`tracing = "0.1.44"`** : contrainte la plus tendue, héritée par
  `src-tauri`, `audit`, `crates/kb`.
- **`tracing-subscriber`** avec `default-features = false` et features
  de base. Le drapeau `default-features = false` est **critique** (cf. P0.3,
  conflit log/tauri-plugin-log). `src-tauri` ajoute la feature `json`
  par-dessus. **Ne pas** supprimer `default-features = false` sans retester
  le boot release.

### Fichiers mojibake OneDrive

Sur la machine actuelle, OneDrive a créé des doublons `M├®moire 2026.tex`
à côté des vrais fichiers `Mémoire 2026.tex` dans les fixtures. Sur un PC
neuf, cela peut se reproduire si le dossier est de nouveau synchronisé.
Symptôme : `cargo test --workspace` échoue sur
`paths_with_spaces_accents_and_long_names` dans
`src-tauri/tests/fs_conflict.rs`. Diagnostic rapide :

```
git status --short | findstr "M├"
```

S'il y a des `??` sur des fichiers mojibake, les supprimer (ils ne sont
pas dans Git, ce sont des créations locales OneDrive). Les vrais
fichiers restent intacts.

### Pièges rencontrés

- **`cargo fmt` reformate tout le workspace**, pas seulement les fichiers
  touchés. Depuis `d8d3c8f` le dépôt est propre : tout diff de formatage
  en dehors de ses fichiers signale un oubli, pas du bruit.
- **Verrou Windows sur `cartouche-audit.exe`** : pendant qu'un audit
  tourne, `cargo run -p cartouche-audit` / `cargo test` ne peuvent pas
  réécrire le binaire (« Accès refusé, os error 5 »). Attendre la fin de
  l'audit, ou lancer `target/debug/cartouche-audit.exe` directement.
- **npm** : `npm ci` signale des vulnérabilités npm, pas encore examinées
  (`npm audit`).
- **`cargo deny` hors du PATH** : installé en local via le binaire
  pré-compilé de taiki-e, pas via `cargo install`. Lancer depuis
  `%TEMP%\cargo-deny-0.20.2-*\cargo-deny.exe` ou l'ajouter au PATH
  si besoin de le relancer souvent.

### Configuration tracing fragile

`tracing-subscriber` **doit** avoir `default-features = false` dans
`[workspace.dependencies]` (`Cargo.toml` racine). Le commentaire au-dessus
de la ligne rappelle pourquoi (conflit avec `tauri-plugin-log`). Ne pas
supprimer ce drapeau sans relancer l'app en dev **et** un test de fumée
release.

### Clés API

Sur la nouvelle machine, la clé Anthropic n'est plus dans le Credential
Manager local. Pour revalider : ouvrir Cartouche → Réglages → Fournisseurs
→ Connecter Anthropic → coller une nouvelle clé (via
<https://console.anthropic.com/settings/keys>). Idem pour OpenAI si on
veut valider P1-3.

### Nomic-embed-text

Le modèle d'embedding **n'est pas automatique**. Sur la nouvelle machine :

```
ollama pull nomic-embed-text
```

Sans ça, `KbService::embed_pending` et le mode hybride retombent sur FTS5
(c'est documenté et testé, mais la vraie valeur du hybride vient avec).

---

## Reprise rapide : commandes essentielles

```powershell
# Cloner (ou pull)
git clone https://github.com/Furyoisivie/Cartouche_LaTeX.git
cd Cartouche_LaTeX
git checkout main
git pull

# Vérifications Rust
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Vérifications frontend
npm ci
npx tsc --noEmit
npm run lint
npx vitest run
$env:CHECK_FROZEN_REQUIRED="1"; npm run build

# Harnais d'audit (rapport dans .audit/<horodatage>/report.md)
cargo run -p cartouche-audit -- --level 1 --only quality,security,dependencies
# avec les fiches de la base de connaissances :
cargo run -p cartouche-audit -- --level 1 --only dependencies --kb <chemin\kb.sqlite>

# Tests TeX réels (MiKTeX ou TeX Live requis)
cargo test -p cartouche --test compile_integration -- --include-ignored

# CI : suivre le dernier run jusqu'au bout
gh run list --limit 2
gh run watch <id> --exit-status

# Avis de tiers (à relancer après changement de dépendances)
node scripts/gen-notices.mjs
node scripts/gen-notices.mjs --check   # vérifie que c'est à jour

# Dev app
npm run tauri dev

# Build NSIS + test de fumée (reproduire la CI Windows localement)
npm run tauri build -- --bundles nsis
powershell -File scripts/smoke-release.ps1 -Seconds 15
```

### Pré-requis machine

- Rust 1.97.0 (vient automatiquement via `rust-toolchain.toml`).
- Node 22+ (tests validés en Node 25 sur la machine actuelle, mais la
  CI utilise Node 22).
- Windows 10/11 avec WebView2.
- Ollama installé (optionnel pour le Palier 2 et le chat).
- `cargo install cargo-deny --locked` (≈ 4 min ; requis pour l'agent
  sécurité). Alternative rapide : télécharger le binaire pré-compilé
  depuis <https://github.com/EmbarkStudios/cargo-deny/releases>.
- Une distribution TeX (MiKTeX sur la machine actuelle) pour les tests
  `compile_integration` en local.
- `gh` authentifié (optionnel : la CI peut aussi se suivre via l'API
  REST GitHub avec le token du Credential Manager Windows).

---

## Pour continuer tout de suite

1. **Palier 4** : rédiger `docs/audit/palier4_spec.md` et démarrer le
   serveur MCP (`rmcp`) exposant les outils de lecture sûrs.
2. Suite de l'audit LLM/RAG (J1 déjà livré en `0cac063`) : J4 filtre par
   projet sur `kb_search`, J2 chunking des `.tex`, J6 enveloppe prompt
   injection.
3. Montées de version disponibles relevées en rédigeant les fiches
   (2026-11-30) : `rusqlite` 0.43, `keyring` 4, `notify` 9 (+ debouncer
   0.8), `process-wrap` 11, `sysinfo` 0.40, `windows` 0.101, `tauri` 2.13.
   Chacune impose de mettre à jour sa fiche (`version_pinned`).
4. Validations manuelles en suspens : P1-3 OpenAI, clé Anthropic,
   `ollama pull nomic-embed-text`, ingestion d'un vrai dossier TeX, test
   réel N2 `--llm-host http://127.0.0.1:11434`.
