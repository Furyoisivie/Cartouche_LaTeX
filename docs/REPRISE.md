<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Reprise de la session Cartouche (mémoire)

Document écrit le 2026-11-11 pour reprendre le projet sur une autre machine,
**mis à jour le 2026-11-11 au soir** (session de reprise sur le nouveau PC).
Il résume **ce qui est fait**, **ce qui reste à faire**, **ce qu'il ne faut
pas oublier** et **les commandes utiles** pour continuer.

Dernier commit de code : `e3f90b2` (Palier 3 tranche D).

> ⚠️ **RAPPEL PRIORITAIRE — avant toute autre chose, et avant tout push :
> lire le rapport de la CI.** Le dernier push (cette mise à jour de la
> mémoire) a été fait sans attendre le verdict du run précédent.
>
> ```
> gh run list --limit 2
> gh run view <id>                     # étapes vertes / rouges
> gh run view --job=<job-id> --log     # détail d'une étape rouge
> ```
>
> Si c'est rouge : corriger **d'abord**, pousser, **attendre la fin du
> run**, et seulement ensuite reprendre le Palier 3.

Dépôt : <https://github.com/Furyoisivie/Cartouche_LaTeX>. Branches `main` et
`master` alignées (on pousse `main` puis `git push origin main:master`).

### Journal de la session du 2026-11-11 (soir, nouveau PC)

| Commit | Contenu |
|---|---|
| `d8d3c8f` | CI : `cargo fmt --all` (19 fichiers jamais formatés, CI rouge depuis le Palier 2) |
| `4b9bb52` | Palier 3 tranche C : agent qualité + parseur cargo-deny 0.20 |
| `773cd16` | Sécurité : `rusqlite` 0.37 → 0.42 (RUSTSEC-2026-0459, SQLite embarqué) |
| `f681f97` | CI : import `Command` inutilisé hors Windows (`provider_real.rs`) |
| `3da93d4` | CI : `texlive-xetex` + `texlive-latex-extra` pour les tests TeX réels Linux |
| `e3f90b2` | Palier 3 tranche D : agent dépendances (`cargo metadata` + fiches kb) |

Machine actuelle : `cargo-deny` 0.20.2 installé, `npm ci` fait, MiKTeX
présent (les tests TeX `--include-ignored` passent en local). Clé
Anthropic **pas encore** recollée, `nomic-embed-text` **pas encore** pullé.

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
  `tracing-subscriber = { default-features = false, features = [...] }`
  dans `src-tauri/Cargo.toml` **et** `audit/Cargo.toml`. **Ne jamais
  retirer** `default-features = false` sur ces lignes sans retester le
  boot de l'app.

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

### Palier 2 : base de connaissances — complet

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

**Reste à valider en vrai** (non bloquant pour avancer) :
1. `ollama pull nomic-embed-text` (≈ 274 Mo) puis `cargo test -p kb`
   et un essai dans `tauri dev` pour voir le mode hybride utiliser un
   vrai vecteur.
2. Ingérer un vrai dossier TeX (ex: `C:\texlive\2026\texmf-dist\doc\latex\tikz\cwl`)
   via le bouton « Ingérer un dossier ».

### Palier 3 : harnais multi-agents externe — en cours (A à D livrés)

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
  **Il n'existe encore aucune fiche** `knowledge_base/dependencies/*.md` :
  à rédiger pour que les contrôles de fiches servent vraiment (idée :
  générer un premier jet depuis `cargo metadata`, puis compléter à la main).
  Findings réels sur le dépôt au 2026-11-11 : `sha2` et `tracing`
  déclarées avec des contraintes différentes selon le membre (Warning) ;
  `sha2` (0.10/0.11), `parking_lot` (0.12/0.13), `thiserror` (1/2) en
  double dans le graphe (Info).

Agents disponibles : `echo`, `security`, `quality`, `dependencies`. Tests
du crate : `cargo test -p cartouche-audit` (13 unitaires + 8 intégration).

Ce qui reste (cinq tranches) :

- **E — agent performance** : détection de benches (`cargo bench --no-run`),
  exécution, comparaison au dernier run. Optionnel.
- **F — niveau 2 (LLM)** : branchement Ollama (via un client minimal
  interne, pas Provider du Palier 1). `refine_level_2` de chaque agent
  appelle le LLM pour expliquer, résumer, prioriser ses findings. Décision
  session : **Ollama direct uniquement** au début, pas OpenAI/Anthropic.
- **G — détection de contradictions renforcée** : passer du simple
  Info/Error opposés sur même (file, line) à des règles plus fines
  (ex: deux Proposals qui modifient les mêmes lignes).
- **H — niveau 3 (propositions)** : chaque proposition porte un diff
  et une `Verification` (`CommandExit` ou `AgentCrossCheck`). L'orchestrateur
  applique le diff dans un **worktree Git temporaire**, lance la
  Verification, et marque `verified: true|false` dans le rapport. Les
  propositions sans Verification ou dont la Verification échoue sont
  rejetées.
- **I — traces structurées** : finitions du `run.json`, timestamps
  partout, lien symbolique optionnel `.audit/latest` → dernier run.

### Palier 4 : serveur MCP + ext/AgentHost + niveaux 4-5 — à venir

- **Rien n'est fait.** Spec à rédiger (`docs/audit/palier4_spec.md`).
- Dépendance crate : `rmcp` (Rust MCP SDK).
- Outils MCP sûrs à exposer (lecture d'abord) : `cartouche_compile`,
  `cartouche_selection`, `cartouche_errors`, `kb_query` (wrapping de la
  commande IPC existante). Chaque outil passe par le modèle de confiance
  (`project/trust.rs`).
- Palier 4 attend que le Palier 3 livre au moins les agents déterministes
  (C, D, F) pour avoir du contenu à exposer.

---

## Dette et points d'attention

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

### CI GitHub : jamais vue verte avant le 2026-11-11

Aucun run vert dans l'historique visible (34 runs : échecs ou annulés).
Cause du trou : les pushs en rafale **annulent** le run précédent
(concurrence du workflow), chaque échec masquait l'étape suivante, et
personne ne regardait la fin des runs. Corrigé étape par étape ce soir :

| Étape | Problème | Correctif |
|---|---|---|
| `cargo fmt` | 19 fichiers non formatés | `d8d3c8f` |
| `cargo clippy` (Linux) | import utilisé seulement sous `cfg(windows)` | `f681f97` |
| `cargo deny` | RUSTSEC-2026-0459 (SQLite via `rusqlite` 0.37) | `773cd16` |
| `cargo test` (Linux) | `subfiles.sty` et `xelatex` absents | `3da93d4` |

**État au moment d'écrire** : **inconnu**. Le run de `e3f90b2` tournait
encore quand ce document a été poussé (le push l'a annulé, le run de ce
commit le remplace et porte le même code). Windows était vert sur
`f681f97` ; Linux n'avait encore jamais dépassé `cargo test`.

À savoir :
- C'est le job **Linux** qui exécute les tests TeX réels
  (`cargo test --workspace -- --include-ignored --skip perf_`). Le job
  Windows n'a pas de TeX ; il fait clippy, tests, build NSIS et la fumée
  release (vert le 2026-11-11).
- `ubuntu-latest` est désormais **ubuntu-26.04**. Les actions
  `checkout@v4` / `setup-node@v4` tournent sur Node 20 déprécié (forcé
  en Node 24) : avertissement, pas bloquant, à mettre à jour un jour.
- **Règle** : pousser, puis **attendre la fin du run** (`gh run watch
  <id> --exit-status`) avant de pousser autre chose.
- Avant chaque push, `cargo run -p cartouche-audit -- --only
  quality,security,dependencies` reproduit fmt, clippy, tests du
  workspace et cargo-deny en local (≈ 1 à 3 min une fois compilé).

### Pièges rencontrés le 2026-11-11

- **`cargo fmt` reformate tout le workspace**, pas seulement les fichiers
  touchés. Depuis `d8d3c8f` le dépôt est propre : tout diff de formatage
  en dehors de ses fichiers signale un oubli, pas du bruit.
- **Verrou Windows sur `cartouche-audit.exe`** : pendant qu'un audit
  tourne, `cargo run -p cartouche-audit` / `cargo test` ne peuvent pas
  réécrire le binaire (« Accès refusé, os error 5 »). Attendre la fin de
  l'audit, ou lancer `target/debug/cartouche-audit.exe` directement.
- **npm** : `npm ci` signale des vulnérabilités npm, pas encore examinées
  (`npm audit`).

### Configuration tracing fragile

Dans **deux** `Cargo.toml` (`src-tauri/Cargo.toml` et `audit/Cargo.toml`),
`tracing-subscriber` **doit** avoir `default-features = false`. Le
commentaire au-dessus de la ligne rappelle pourquoi. Ne pas supprimer ce
drapeau sans relancer l'app en dev **et** un test de fumée release.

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
git checkout master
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

# Avis de tiers
node scripts/gen-notices.mjs --check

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
- Ollama installé (optionnel pour le Palier 2).
- `cargo install cargo-deny --locked` (≈ 4 min ; requis pour l'agent
  sécurité, installé sur la machine actuelle).
- Une distribution TeX (MiKTeX sur la machine actuelle) pour les tests
  `compile_integration` en local.
- `gh` authentifié pour suivre la CI.

---

## Pour continuer tout de suite

1. **Vérifier la CI EN PRIORITÉ** (`gh run list --limit 2`), voir le
   rappel en tête de document et l'état ci-dessus
   dans « CI GitHub ». Si une étape Linux est encore rouge, c'est
   probablement une étape jamais atteinte jusqu'ici (avis de tiers,
   TypeScript, ESLint, Vitest, build, fumée simulée) : lire le log
   (`gh run view --job=<id> --log`) et corriger.
2. Traiter les findings réels de l'agent dépendances : aligner `sha2` et
   `tracing` (idéalement via `[workspace.dependencies]`).
3. Rédiger les premières fiches `knowledge_base/dependencies/*.md`
   (au moins les dépendances directes critiques : rusqlite, tauri, tokio,
   reqwest, keyring...) pour que l'agent dépendances serve avec `--kb`.
4. **Tranche F** (niveau 2, Ollama) — plus utile que E (performance,
   optionnelle) : c'est un prérequis du Palier 4.
5. Validations manuelles en suspens : P1-3 OpenAI, clé Anthropic,
   `ollama pull nomic-embed-text`, ingestion d'un vrai dossier TeX.
