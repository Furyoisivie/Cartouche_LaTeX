<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Palier 2 : base de connaissances locale (SQLite FTS5 + sqlite-vec)

But : poser un socle de recherche documentaire local, fiable, versionnable
et consultable uniformément par les fournisseurs du Palier 1 et (au Palier
3/4) par les agents d'audit. Une seule base, un seul fichier, un seul
trait d'accès, pas de service à lancer.

Référence de conception : `phase1_diagnostic.md` §8.4.

## Décisions tranchées

- **Stockage** : SQLite 3 avec extensions FTS5 (plein texte) et `sqlite-vec`
  (recherche vectorielle). Un fichier `.sqlite` par bibliothèque de
  connaissances (par défaut dans `AppDirs::data/knowledge/cartouche.sqlite`).
- **Embeddings** : Ollama `nomic-embed-text` via le client déjà en place
  (`crate::ollama::client`). Dimensions à figer au premier run selon la
  réponse de `/api/embeddings` (768 pour `nomic-embed-text`). Si Ollama
  n'est pas disponible, l'ingestion se poursuit **sans** embeddings et la
  recherche retombe sur FTS5 seule (dégradation douce).
- **Mise à jour incrémentale** : clé primaire externe = hash SHA-256 du
  contenu normalisé. Un fichier à la même source et au même hash n'est pas
  ré-ingéré. Changement de hash ⇒ ré-indexation de ce document seul.
- **Interface unique** : trait `KnowledgeBase` dans une nouvelle crate
  workspace `crates/kb`. Côté `src-tauri`, service `kb/` qui l'instancie et
  expose quelques commandes IPC (`kb_search`, `kb_ingest_folder`,
  `kb_stats`).
- **Français** partout, pas de tiret cadratin, code et messages en
  français comme le reste du dépôt.

## Arborescence du corpus (reprise du diagnostic)

Le dossier `knowledge_base/` (hors Cargo, cohabitation avec le dépôt ou au
chemin configuré par `kb.rootDir`) héberge le corpus brut :

```
knowledge_base/
├── rust/          # docs, README, RUSTSEC, CHANGELOGs crates critiques
├── ai/            # notes IA, prompts, patterns
├── frameworks/    # Tauri, Solid, CodeMirror, PDF.js
├── dependencies/  # fiches 14 champs par bibliothèque (voir §Fiches ci-dessous)
├── security/      # advisories, politiques, memos d'audit
├── architecture/  # décisions (ADR), schémas
├── benchmarks/    # résultats criterion, mesures perf
├── references/    # LaTeX, cahier des charges, revues, cahiers externes
└── metadata/      # YAML/JSON de supervision du corpus (versions, licences)
```

Les répertoires `cwl/` (Command Word Lists) et les `.sty` utilisateur
(dont `iker.sty`) sont des **sources** d'ingestion, pas des dossiers du
corpus (ils vivent dans la distribution TeX et dans le projet LaTeX).

## Schéma SQLite

Un seul fichier, trois tables normales + deux « tables virtuelles » FTS5 /
vec.

```sql
-- Noyau : un document = un tuple (source_kind, source_path, content_hash).
CREATE TABLE doc (
  id             INTEGER PRIMARY KEY,
  source_kind    TEXT    NOT NULL,       -- 'cwl', 'sty', 'package_doc', 'file', ...
  source_path    TEXT    NOT NULL,       -- chemin canonique source
  content_hash   TEXT    NOT NULL,       -- sha256 du contenu normalisé
  title          TEXT,
  content        TEXT    NOT NULL,       -- texte canonique (UTF-8, NFC, LF)
  bytes          INTEGER NOT NULL,
  created_at_ms  INTEGER NOT NULL,       -- ingestion (unix millis UTC)
  updated_at_ms  INTEGER NOT NULL,       -- dernière ré-ingestion
  UNIQUE(source_kind, source_path, content_hash)
);

-- Métadonnées (niveau document) : 1 ligne doc ↔ 0..n lignes meta.
CREATE TABLE doc_meta (
  doc_id         INTEGER NOT NULL REFERENCES doc(id) ON DELETE CASCADE,
  key            TEXT    NOT NULL,       -- 'source_url', 'retrieved_at', 'verified_at',
                                         -- 'ref_version', 'license', 'reliability',
                                         -- 'validity', 'tags', 'package', 'section', ...
  value          TEXT    NOT NULL,
  PRIMARY KEY (doc_id, key)
);

-- FTS5 : chercher dans title + content en plein texte.
CREATE VIRTUAL TABLE doc_fts USING fts5(
  title, content,
  content='doc', content_rowid='id',
  tokenize='unicode61 remove_diacritics 2'
);

-- Embeddings par document. Une seule ligne par doc, fixée à 768 flottants
-- (nomic-embed-text). D'autres dimensions possibles plus tard : on recréera
-- la table virtuelle sous un autre nom si on change de modèle.
CREATE VIRTUAL TABLE doc_vec USING vec0(
  doc_id INTEGER PRIMARY KEY,
  embedding FLOAT[768]
);

-- Événements d'ingestion (trace, utile pour debug et observabilité).
CREATE TABLE ingestion_log (
  id             INTEGER PRIMARY KEY,
  started_at_ms  INTEGER NOT NULL,
  finished_at_ms INTEGER,
  source_kind    TEXT    NOT NULL,
  source_root    TEXT    NOT NULL,
  added          INTEGER NOT NULL DEFAULT 0,
  updated        INTEGER NOT NULL DEFAULT 0,
  skipped_same   INTEGER NOT NULL DEFAULT 0,
  errors         INTEGER NOT NULL DEFAULT 0,
  notes          TEXT
);
```

### Fiches dépendances (14 champs)

Les documents de `knowledge_base/dependencies/*.md` sont des fiches YAML
front-matter + markdown. Front-matter obligatoire :

```yaml
name: tokio
kind: crate                 # crate | npm | tool | service
version_pinned: 1.54.1
license: MIT
upstream: https://tokio.rs
repo: https://github.com/tokio-rs/tokio
maintained: true
last_release_at: 2026-11-04
alternatives: [smol, async-std]
security_notes: RUSTSEC-... | aucun
performance_notes: ...
licensing_fit: compatible GPL-3.0+
risks: ...
our_use: pty, ollama, http
decision: retenu                # retenu | évalué | rejeté
```

14 champs ↔ 14 `doc_meta` rows pour cette fiche. Permet de requêter par
`WHERE key='license' AND value='MIT'` sans parser le YAML.

## Interface Rust (crate `crates/kb`)

```rust
pub struct Kb { /* connexion SQLite, embeddings client */ }

pub struct Document<'a> {
    pub source_kind: &'a str,
    pub source_path: &'a str,
    pub title: Option<&'a str>,
    pub content: Cow<'a, str>,
    pub meta: &'a [(&'a str, &'a str)],
}

pub struct SearchHit {
    pub doc_id: i64,
    pub title: Option<String>,
    pub snippet: String,       // extrait FTS5 (highlight)
    pub score: f32,            // BM25 ou distance cosine selon mode
    pub meta: Vec<(String, String)>,
}

impl Kb {
    /// Ouvre ou crée la base. Charge `sqlite-vec`, applique les migrations.
    pub fn open(path: &Path) -> Result<Self, KbError>;

    /// Ingère un document. Retourne l'id (créé ou existant). Idempotent sur
    /// (source_kind, source_path, content_hash).
    pub fn ingest(&self, doc: Document<'_>) -> Result<i64, KbError>;

    /// Attache l'embedding au document. Appelée après ingest si le client
    /// d'embeddings est disponible. 768 flottants, exact.
    pub fn attach_embedding(&self, doc_id: i64, embedding: &[f32]) -> Result<(), KbError>;

    /// Recherche plein texte (FTS5, BM25).
    pub fn search_fts(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, KbError>;

    /// Recherche vectorielle (cosine, vec0).
    pub fn search_vec(&self, embedding: &[f32], limit: usize) -> Result<Vec<SearchHit>, KbError>;

    /// Hybride : fusion rang FTS5 + rang vec par Reciprocal Rank Fusion (k=60).
    pub fn search_hybrid(&self, query: &str, embedding: Option<&[f32]>, limit: usize)
        -> Result<Vec<SearchHit>, KbError>;

    /// Suppression par source.
    pub fn forget(&self, source_kind: &str, source_path: &str) -> Result<usize, KbError>;

    pub fn stats(&self) -> Result<KbStats, KbError>;
}
```

- `KbError` : `IpcError`-compatible côté `src-tauri` (via mapping local).
- Pas d'async : SQLite est synchrone, les opérations courtes. Les
  embeddings (appel Ollama) se font **avant** `attach_embedding`, en async,
  côté `src-tauri`.

## Branchement `src-tauri`

Nouveau module `src-tauri/src/kb/` :
- `service.rs` : enveloppe `Kb`, injecte le client Ollama pour embeddings.
- `ingest.rs` : connecteurs d'ingestion par `source_kind`.
- Commandes IPC (ajoutent 3 au contrat, 70 → 73) :
  - `kb_search(req: { query: String, limit: u32, mode: 'fts'|'vec'|'hybrid' }) -> SearchHit[]`
  - `kb_ingest_folder(req: { root: String, source_kind: String }) -> IngestionSummary`
  - `kb_stats() -> KbStats`
- `ipc_contract` : mettre à jour le compteur et les exemples.

## Ingestion initiale (sources)

| Source | Détection | Transformation |
|---|---|---|
| `.cwl` (dossier `C:\texlive\...\doc\latex\...\cwl\` ou équivalent MiKTeX, ou projet) | Scanner récursif | Une ligne = une commande ou un environnement. Document = un `.cwl`, `content` = fichier brut, `meta.package` = nom du fichier sans extension. |
| `.sty` (projet utilisateur, dont `iker.sty`) | Dans la racine du projet Cartouche ouvert | Document = un `.sty`, `title` = nom, `meta.kind=user-style`. Commentaires d'en-tête reconnus (`\ProvidesPackage{..}[2026/01/01 v1.0 description]`). |
| Doc des paquets (README, `.txt`, `.md`, `.tex` dans `doc/`) | Scanner récursif | Document = un fichier, `title` = première ligne non vide. Extraction naive UTF-8. |
| Fiches `dependencies/*.md` | Dossier `knowledge_base/dependencies/` | Front-matter YAML → `doc_meta`, corps → `doc.content`. |

Les scanners sont dans `src-tauri/src/kb/ingest.rs`, pas dans la crate
`kb` (qui reste pure stockage/requête).

## Tests déterministes

- Crate `crates/kb` :
  - `tests/fixtures/corpus/` : petit corpus versionné (3 `.cwl`, 1 `.sty`,
    2 fiches dépendances, 1 README paquet), 7 documents en tout.
  - `tests/kb_basic.rs` : open, ingest 7 docs, search_fts queries connues,
    idempotence (ingérer deux fois ne crée pas de doublon), `forget`.
  - `tests/kb_vec.rs` (ignored, sauf si `CARTOUCHE_KB_EMBEDDING_FIXTURE=1`)
    : vérifie `attach_embedding` + `search_vec` avec des vecteurs
    pré-calculés commités dans la fixture (plutôt que de rappeler Ollama
    en test).
- Côté `src-tauri` :
  - `ipc_contract` : compteur passe à 73, exemples pour les 3 nouvelles
    commandes.

## Tranches d'implémentation (ordre)

1. **Tranche A — crate `kb` nue** : schéma, `open`, `ingest`, `forget`,
   `search_fts`, `stats`. Tests déterministes sur corpus. Pas d'embedding.
2. **Tranche B — vec** : `sqlite-vec`, `attach_embedding`, `search_vec`,
   `search_hybrid` (RRF). Tests avec vecteurs pré-calculés.
3. **Tranche C — scanners d'ingestion** : `.cwl`, `.sty`, fiches
   `dependencies`, README paquets. Dans `src-tauri/src/kb/ingest.rs`.
4. **Tranche D — commandes IPC + mock front** : `kb_search`,
   `kb_ingest_folder`, `kb_stats`. Pas d'UI encore.
5. **Tranche E — embeddings vivants via Ollama** : pipeline `ingest →
   embedding → attach`. `nomic-embed-text` si disponible.
6. **Tranche F — UI de recherche simple** : optionnel pour cette phase,
   la section Réglages > Base de connaissances expose `kb_stats` et un
   bouton « Réindexer ». Recherche directement utilisable par les
   fournisseurs (Palier 1) via l'API ; le branchement UI riche viendra
   avec le Palier 3.

Chaque tranche se termine par un `git commit` et la CI verte.

## Hors scope du Palier 2

- RAG contextuel automatique dans le chat (greffe à prévoir au Palier 3
  via les agents, ou plus tôt en option).
- Chunking intelligent (par section LaTeX, par classe de token) : au
  début, un document = une unité. On affinera après mesure.
- Recherche multimodale (images, PDF rendus). On reste texte pur.
- Hosts distants : la base n'est **jamais** synchronisée en dehors de la
  machine.
