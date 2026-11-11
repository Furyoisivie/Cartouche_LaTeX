<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Palier 3 : harnais multi-agents d'audit externe

But : exécuter sur le dépôt un audit multi-dimensions (sécurité, qualité,
performance, dépendances), **sans intégrer** la logique dans le binaire
Cartouche distribué à l'utilisateur, en respectant les trois règles d'or
reprises du diagnostic Phase 1 §8.2–8.5 :

1. **Outil déterministe d'abord**. Chaque agent s'appuie en premier lieu
   sur un outil qui ne ment pas (cargo audit/deny, clippy, cargo test,
   benchmarks criterion, base de connaissances). Le LLM n'intervient que
   pour **lire et expliquer** les sorties, pas pour les remplacer.
2. **Aucune correction sans vérification technique indépendante**.
   L'orchestrateur n'accepte jamais une proposition au seul motif qu'un
   agent la recommande. Une correction suggérée doit être validée par un
   autre outil (ou un autre agent) avant d'être consignée.
3. **Niveaux 1 à 3 seulement, pas d'application automatique**. Audit
   passif, audit approfondi multi-agents, proposition de correction
   (diff). Les niveaux 4 (application contrôlée) et 5 (surveillance
   continue) sont réservés au Palier 4.

## Architecture

Crate workspace `audit/` (ajoutée à `Cargo.toml` members), binaire
`cartouche-audit`. **Aucune dépendance à Tauri**, aucune dépendance à
`src-tauri`. Peut dépendre de `crates/kb` pour lire la base de
connaissances du Palier 2.

```
audit/
├── Cargo.toml
├── src/
│   ├── lib.rs           # types publics, trait Agent, Orchestrator
│   ├── main.rs          # CLI `cartouche-audit`
│   ├── trace.rs         # journalisation structurée vers un dossier
│   ├── report.rs        # sérialisation markdown + JSON
│   ├── runner.rs        # invocation d'outils externes (process-wrap)
│   ├── llm.rs           # client Ollama pour le raisonnement (facultatif)
│   └── agents/
│       ├── mod.rs
│       ├── security.rs      # cargo deny check, cargo audit
│       ├── quality.rs       # cargo clippy, cargo test
│       ├── performance.rs   # cargo bench (criterion)
│       └── dependencies.rs  # 14 champs via base de connaissances
└── tests/
    ├── orchestrator.rs  # orchestrateur sur fixtures
    └── fixtures/
```

### Contrats

Trait `Agent` dans `lib.rs` :

```rust
pub trait Agent: Send + Sync {
    /// Nom stable, utilisé dans les rapports et pour le fichier de trace.
    fn name(&self) -> &str;
    /// N1 : exécute l'outil déterministe, remonte un AgentReport avec les
    /// findings bruts et les codes de retour. Pas d'appel LLM ici.
    fn run_level_1(&self, ctx: &AuditContext) -> AgentReport;
    /// N2 : enrichit le rapport N1 avec un raisonnement LLM facultatif.
    /// Peut réinterroger un outil si nécessaire (par exemple cargo check
    /// après avoir lu une erreur clippy).
    fn refine_level_2(&self, prev: AgentReport, ctx: &AuditContext) -> AgentReport {
        prev // par défaut : pas de LLM, retourne tel quel
    }
    /// N3 : propose des corrections sous forme de diff(s), chacune portant
    /// un indicateur de confiance et la source de vérification exigée.
    fn propose_level_3(&self, prev: &AgentReport, ctx: &AuditContext) -> Vec<Proposal> {
        Vec::new()
    }
}

pub struct AuditContext {
    pub repo: PathBuf,
    pub level: u8,               // 1, 2 ou 3
    pub trace_dir: PathBuf,      // knowledge_base/audit/<run_id>/
    pub kb_path: Option<PathBuf>,
    pub llm: Option<LlmConfig>,  // host Ollama, modèle de raisonnement
}

pub struct AgentReport {
    pub agent: String,
    pub findings: Vec<Finding>,
    pub tool_outputs: Vec<ToolOutput>, // stdout/stderr/exit_code horodatés
    pub reasoning: Option<String>,     // texte LLM (N2+), jamais au N1
    pub duration_ms: u64,
}

pub struct Finding {
    pub id: String,                // stable, ex: "security/rustsec/2024-0370"
    pub severity: Severity,        // Info | Warning | Error | Critical
    pub category: String,          // security | quality | perf | dependency
    pub summary: String,           // une ligne
    pub detail: String,            // contexte complet (sortie outil, extrait)
    pub source_tool: String,       // "cargo deny", "clippy", ...
    pub location: Option<FileLoc>, // fichier:ligne quand pertinent
}

pub struct Proposal {
    pub finding_id: String,
    pub rationale: String,
    pub diff: String,              // unified diff, jamais appliqué ici
    pub verification: Verification, // outil + commande qui doit passer vert
    pub confidence: f32,           // 0.0..=1.0
}

pub enum Verification {
    CommandExit(String, Vec<String>), // ex: cargo check --workspace
    AgentCrossCheck(String),          // ex: faire tourner QualityAgent
}
```

### Orchestrator

`Orchestrator::run(level, agents, ctx)` :

1. Pour chaque agent, lance **en parallèle** `run_level_1` (ou `refine_level_2` / `propose_level_3` selon le niveau).
2. Collecte les `AgentReport`.
3. Au N2, **détecte les contradictions** : deux findings sur le même
   `location` avec des sévérités opposées, ou deux `Proposal` qui
   touchent le même fichier aux lignes qui se chevauchent sans
   compatibilité. Marqué dans le rapport final comme `Contradictions`.
4. Au N3, **ne retient une proposition que si** sa `Verification` passe
   (exécutée par l'orchestrateur après l'application *simulée* du diff
   dans un dossier temporaire).
5. Sérialise un rapport final : `<trace_dir>/report.md` (lisible) et
   `<trace_dir>/report.json` (structuré).
6. Toutes les sorties d'outils sont archivées dans
   `<trace_dir>/tools/<agent>/<n>.txt`.

Les agents **n'exécutent jamais** de commande en dehors de ce qu'autorise
`runner.rs`. Liste blanche initiale :

- `cargo deny check <sous-arg>`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo bench --workspace`
- `cargo tree ...`

Aucune commande ne touche au réseau, sauf `cargo deny check` (base
RustSec) et les appels Ollama (loopback local).

### LLM et base de connaissances

- `llm.rs` : client Ollama minimal, utilisé par les agents au N2 pour
  résumer leurs findings. Modèle configurable
  (`CARTOUCHE_AUDIT_MODEL`, défaut `llama3.2`). Aucun appel LLM au N1.
- Les agents peuvent interroger la base `crates/kb` en lecture seule
  pour contextualiser (fiches 14 champs pour les dépendances).

### CLI

```
cartouche-audit [--level 1|2|3]
                [--repo <chemin>]
                [--out <dossier>]
                [--kb <fichier.sqlite>]
                [--only security,quality,perf,deps]
                [--llm-host http://127.0.0.1:11434 --llm-model llama3.2]
                [--json-only]
```

Codes de retour :

- `0` : audit terminé sans finding de sévérité `Error` ni `Critical`.
- `1` : findings bloquants trouvés.
- `2` : au moins un outil déterministe a échoué (crash inattendu).

## Tranches d'implémentation

1. **A. Squelette + CLI**. Crate `audit`, trait `Agent`,
   `Orchestrator::run` qui lance un agent « echo » de démonstration.
   Rapport markdown. Tests sur un dépôt fixture minimal.
2. **B. Agent sécurité**. Wrappe `cargo deny check`. Génère les
   findings avec `id = deny/<section>/<avis>`.
3. **C. Agent qualité**. Wrappe `cargo clippy` (toutes cibles,
   `-D warnings`) et `cargo test --workspace`. Un finding par warning
   clippy. Échecs de test consolidés.
4. **D. Agent dépendances**. Lit `cargo tree` + interroge la base
   `kb` (fiches dependencies) pour chaque crate ; signale les crates
   sans fiche, les licences non conformes, les versions désalignées.
5. **E. Agent performance**. Détecte si des benches existent (`cargo
   bench --workspace --no-run`), les exécute. Compare au dernier run
   si `trace_dir` précédent fourni. Optionnel : skip si pas de benches.
6. **F. Niveau 2 (LLM)**. Chaque agent appelle Ollama pour résumer
   ses findings et proposer un contexte. Jamais au N1.
7. **G. Détection de contradictions**. Dans l'orchestrateur, au N2.
8. **H. Niveau 3 (propositions + vérifications)**. Un diff par
   proposition, vérification systématique dans un worktree
   temporaire. Les propositions non vérifiées sont marquées
   « rejetées » avec motif.
9. **I. Traces structurées**. `<trace_dir>/run.json` complet,
   `report.md` lisible, archivage des sorties brutes d'outils.

Chaque tranche se termine par un `git commit` et la CI verte. Les
tests Rust de cette crate sont inclus dans `cargo test --workspace` ;
tests longs (bench, LLM, outils externes) sont `#[ignore]` par défaut.

## Hors scope du Palier 3

- Application automatique de corrections : Palier 4.
- Serveur MCP exposant les findings à un IDE : Palier 4.
- Surveillance continue (CI permanente) : Palier 4.
- UI dans Cartouche pour afficher les rapports : plus tard, après
  Palier 4. Le rapport brut est consulté comme un fichier local.
