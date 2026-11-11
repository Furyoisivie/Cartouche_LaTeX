<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Palier 1b : brancher la couche fournisseurs a l'application

Prerequis deja en place et commites (Palier 1a) : `src-tauri/src/secrets/` (SecretStore,
KeyringStore, MemoryStore) et `src-tauri/src/provider/` (ProviderConfig, ProviderKind,
RemoteClient OpenAI + Anthropic, lecteur SSE, net_err/http_err, remote_model). Decisions : cles
API dans le Windows Credential Manager via keyring ; fournisseurs Ollama + compatible OpenAI +
Anthropic ; garde-fou d'envoi distant explicite.

But : rendre la couche utilisable dans l'interface, sans casser le chat Ollama existant, en
gardant le contrat IPC vert des deux cotes. Francais partout, aucun tiret cadratin.

## Contrat IPC additionnel (source de verite des deux pistes)

5 nouvelles commandes (65 -> 70). Mettre a jour la liste `with_commands!` et le test de comptage
dans `src-tauri/src/ipc/mod.rs`, la liste `COMMAND_NAMES` et les wrappers dans
`src/ipc/commands.ts`, les exemples dans `src-tauri/src/ipc/examples.rs`, les types TS dans
`src/ipc/types.ts`, le faux backend `src/ipc/mock/`, et les comptages Vitest.

| Commande | Requete | Reponse |
|---|---|---|
| `provider_list` | (aucune) | `ProviderInfo[]` |
| `provider_upsert` | `{ req: ProviderUpsertReq }` | `ProviderInfo` |
| `provider_remove` | `{ req: { id: string } }` | `void` |
| `provider_set_key` | `{ req: { id: string, key: string } }` | `void` (cle vide = suppression) |
| `provider_models` | `{ req: { id: string } }` | `ModelInfo[]` |

Types (Rust `ipc/types.rs` + TS `types.ts`, camelCase) :
- `ProviderInfo { id: string, kind: ProviderKind, label: string, baseUrl: string, enabled: bool, defaultModel: string | null, isRemote: bool, hasKey: bool }`
- `ProviderUpsertReq { id: string, kind: ProviderKind, label: string, baseUrl: string, enabled: bool, defaultModel: string | null }`
- `ProviderKind = 'ollama' | 'openaiCompat' | 'anthropic'` (reutiliser `crate::provider::ProviderKind`, deja serde camelCase).
- Etendre `ChatStartReq` avec `#[serde(default)] providerId?: string | null`. Absent ou `"ollama"` (ou l'id du Ollama integre) => chemin Ollama actuel inchange ; sinon routage vers le fournisseur distant.

Codes d'erreur reutilises : `Restricted` (401/403), `ModelNotFound` (404), `Unavailable`,
`Network`, `Timeout`, `InvalidArgument`. Messages en francais.

## Track A : coeur Rust (`src-tauri/`)

1. `settings` : persister la liste des fournisseurs distants. Cle `ai.providers` (JSON, tableau de
   ProviderConfig), defaut vide. Ne jamais y mettre de cle API. Ajouter au schema et au store, et a
   la liste des cles de reglages si une telle liste existe (verifier le test de comptage des cles).
2. Nouveau service `ProviderManager` (etat partage, ex. `src-tauri/src/provider/manager.rs` ou dans
   `state::Core`) :
   - charge/sauve la liste depuis `settings` ;
   - detient un `Arc<dyn SecretStore>` (KeyringStore en production, injectable pour les tests) ;
   - `list() -> Vec<ProviderInfo>` (calcule isRemote et hasKey) ;
   - `upsert`, `remove` (supprime aussi la cle), `set_key` (vide => delete) ;
   - `models(id)` : construit un `RemoteClient` et appelle `list_models` ;
   - `chat(id, req, keep_alive, sink)` : construit un `RemoteClient` et diffuse dans le `ChatSink`
     avec la meme coalescence 16 ms et les memes evenements (`Loading` facultatif, `Delta`, `Done`,
     `Error`) que `OllamaService::chat_start` ; gere l'annulation via la table des chats.
3. Router `ai_chat_start` (commande existante) selon `providerId`. Garder l'implementation Ollama
   intacte pour le chemin local. Mutualiser si possible la coalescence (extraire un helper partage
   plutot que dupliquer).
4. Injecter le `SecretStore` dans `Core`/`CoreOptions` (KeyringStore par defaut, MemoryStore dans
   les tests existants pour ne pas toucher au trousseau).
5. `ipc/commands/provider.rs` : les 5 commandes. Les enregistrer dans `ipc/mod.rs`. Mettre a jour le
   test de comptage (70) et les commentaires « 65 commandes ».
6. `ipc/examples.rs` : un exemple de `ProviderInfo` (et des types de requete si le contrat l'exige).
7. Tests : manager avec `MemoryStore` et un fournisseur OpenAI simule (wiremock) pour `models` et le
   routage de `chat` ; set_key/remove ; routage `ai_chat_start` vers un distant. Ne jamais appeler
   le vrai trousseau dans les tests.
8. Verifier : `cargo test --workspace`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt
   --check`, `cargo deny check`, `node scripts/gen-notices.mjs --check`.

Garde-fou d'egress : cote coeur, aucune donnee de projet n'est envoyee a un fournisseur distant
autrement que par un `ai_chat_start` explicite portant son `providerId`. Pas d'appel distant
automatique au demarrage ni au sondage.

## Track B : interface (`src/`)

1. Contrat : `src/ipc/commands.ts` (COMMAND_NAMES + 5 wrappers), `src/ipc/types.ts` (nouveaux
   types + `providerId?` sur ChatStartReq), faux backend `src/ipc/mock/` (fournisseurs en memoire,
   `provider_models` renvoie une liste simulee, `provider_set_key` memorise un booleen hasKey,
   routage chat distant simule en flux). Mettre a jour les comptages Vitest.
2. Reglages (`src/settings/`) : une section « Fournisseurs d'IA » :
   - liste des fournisseurs (label, type, hote, actif, cle presente ou non) ;
   - ajouter/editer/supprimer (type Ollama local, compatible OpenAI, Anthropic ; hote ; modele par
     defaut) ;
   - champ cle API (saisie masquee, jamais reaffichee ; bouton definir/effacer via `provider_set_key`) ;
   - bouton « Tester » qui appelle `provider_models` et affiche le resultat ou l'erreur.
   - Respecter l'esthetique existante (angles nets, filets, pas d'encadres arrondis « IA »).
3. Chat (`src/assistant/`) : un selecteur de fournisseur en plus du `ModelPicker`. Le modele propose
   vient du fournisseur choisi (`provider_models`, ou la liste Ollama pour le local). Passer
   `providerId` dans `ai_chat_start`.
4. Garde-fou d'egress visible : quand le fournisseur selectionne est distant (`isRemote`), afficher
   un indicateur clair « envoi distant » pres du composeur, et un avertissement au premier envoi
   vers ce fournisseur (consentement memorise par fournisseur, ex. localStorage).
5. Etats : fournisseur sans cle, hote injoignable (erreur de `provider_models`), aucun modele.
6. Verifier : `npx tsc --noEmit`, `npm run lint`, `npx vitest run`, `npm run build` (budget de
   taille respecte ; ne pas charger de nouveau gros module au demarrage), et une capture de la
   section Reglages fournisseurs et du selecteur dans le chat (mode simule).

## Integration et revue
Apres les deux pistes : build complet sous Linux (WebKitGTK), verifier le contrat (tsc + Vitest +
exemples Rust), un chat distant simule bout en bout dans l'appli reelle si possible, puis une courte
revue independante ciblee sur la gestion des cles (jamais en clair, jamais journalisees), le
garde-fou d'egress, et l'absence de regression du chat Ollama.
