<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Palier 1b, Track A (coeur Rust) : rapport

Branchement de la couche fournisseurs distants a l'application, sans regression du
chat Ollama local. Francais partout, aucun tiret cadratin.

## Perimetre livre

1. Persistance de la liste des fournisseurs dans les reglages, cle `ai.providers`
   (tableau JSON de `provider::ProviderConfig`, defaut vide, jamais de cle API).
   Nouveau `Kind::Providers` dans `settings/schema.rs` (validation par
   deserialisation), cle ajoutee a `keys()`, test de comptage porte de 68 a 69.
2. Nouveau service `ProviderManager` (`src-tauri/src/provider/manager.rs`), detenu
   dans `state::Core` sous `Arc<ProviderManager>`.
3. Routage de `ai_chat_start` selon `providerId`.
4. Injection d'un `Arc<dyn SecretStore>` dans `Core` via `CoreOptions`.
5. Cinq commandes IPC `provider_*` (`ipc/commands/provider.rs`), enregistrees dans
   `with_commands!`, comptage porte de 65 a 70.
6. Nouveaux types IPC `ProviderInfo`, `ProviderUpsertReq`, `ProviderSetKeyReq` et
   champ `providerId` sur `ChatStartReq` ; exemple `ProviderInfo` dans `examples.rs`.
7. Tests (wiremock + MemoryStore) unitaires et d'integration.

## Contrat IPC (cote Rust)

Cinq commandes ajoutees, exactement selon la table du spec :

| Commande | Requete | Reponse |
|---|---|---|
| `provider_list` | (aucune) | `ProviderInfo[]` |
| `provider_upsert` | `ProviderUpsertReq` | `ProviderInfo` |
| `provider_remove` | `IdReq` (`{ id }`) | `void` |
| `provider_set_key` | `ProviderSetKeyReq` (`{ id, key }`) | `void` (cle vide = suppression) |
| `provider_models` | `IdReq` (`{ id }`) | `ModelInfo[]` |

Types (serde camelCase) : `ProviderInfo { id, kind, label, baseUrl, enabled,
defaultModel, isRemote, hasKey }`, `ProviderUpsertReq` (memes champs sauf isRemote et
hasKey), `ProviderKind` reutilise depuis `crate::provider`. Les noms de champs sont
alignes sur les types TypeScript de Track B (verifies : identiques).

`COMMANDS.len() == 70`, 21 evenements inchanges. L'exemple `ProviderInfo` est ecrit
par `tests/ipc_contract.rs` dans `target/ipc-examples/` pour validation par Track B.

## Routage du chat et coalescence partagee

La coalescence a 16 ms a ete extraite dans un composant partage `ChatCoalescer`
(`ollama/mod.rs`) : meme tampon `(contenu, raisonnement, horodatage)`, meme cadence,
meme sequence d'evenements (`Delta`*, puis `Done` ou `Error`). `OllamaService::chat_start`
l'utilise desormais (comportement inchange, verifie par `ollama_mock`), et
`ProviderManager::chat` l'utilise aussi. Le `Loading` reste facultatif : il n'est emis
que par le chemin Ollama (chargement d'un modele local), jamais pour un distant.

`ai_chat_start` route selon `req.provider_id` : absent, vide ou `"ollama"` => chemin
Ollama local inchange ; tout autre id => `ProviderManager::chat`. L'annulation
(`ai_chat_cancel`) agit sur les deux tables de chats (l'identifiant n'existe que d'un
cote). Chaque service garde sa propre table d'annulation.

## Secrets et garde-fou d'egress

Les cles API vivent uniquement dans le `SecretStore` (KeyringStore en production,
injecte ; MemoryStore dans tous les tests, donc jamais de contact avec le trousseau de
l'OS). `ProviderInfo` ne renvoie jamais la cle, seulement `hasKey`. `provider_remove`
supprime aussi la cle ; `provider_set_key` avec une valeur vide la supprime.

Garde-fou d'egress respecte : aucun appel distant au demarrage ni au sondage. La liste
se charge depuis les reglages (`attach`), sans reseau. Un appel distant n'a lieu que
dans `provider_models` ou un `ai_chat_start` portant explicitement un `providerId`.
Verifie par un test d'integration (liste vide au demarrage, clef absente du disque).

## Persistance

`ProviderManager` detient la liste en memoire (source de verite) et la recopie dans
`ai.providers` a chaque mutation (`upsert`, `remove`) via `SettingsStore::apply_patch`.
Un lien faible vers `Core` est cable apres construction (`attach`), comme le hook de
compilation. Sans coeur cable (tests unitaires du manager), la sauvegarde est un no-op
et la liste vit en memoire, ce qui rend le service testable sans reglages ni reseau.

## Resultats des tests

- `cargo test -p cartouche --lib` : 129 tests OK (dont 7 nouveaux pour le manager :
  upsert/list/remove, set_key + hasKey, suppression de cle, `models` via serveur
  OpenAI simule, `chat` distant diffuse dans un sink enregistreur, fournisseur
  desactive, fournisseur inconnu).
- `cargo test -p cartouche --test provider_routing` : 2 tests OK (persistance
  `ai.providers` + flux distant de bout en bout ; suppression efface cle et entree).
- `cargo test -p cartouche --test ollama_mock` : 2 tests OK (aucune regression du chat
  Ollama).
- `cargo test -p cartouche --test ipc_contract` : exemples ecrits, comptages (70
  commandes) OK, `matches_frontend_lists_when_present` OK (Track B a deja mis a jour
  `commands.ts`). Seul `settings_keys_match_types_ts` echoue tant que Track B n'a pas
  ajoute la cle `ai.providers` cote TypeScript (voir note ci-dessous).
- `cargo test -p synctex -p texlog -p texmeta` : OK.
- `cargo clippy --workspace --all-targets -- -D warnings` : OK.
- `cargo fmt --all --check` : OK.
- `cargo deny check` : OK (aucune nouvelle dependance).
- `node scripts/gen-notices.mjs --check` : OK.

## Note de contrat pour Track B

Ajoutee a `docs/contract_change_requests.md` (prefixe « Track A »). La persistance via
la cle de reglage `ai.providers` impose, pour que
`tests/ipc_contract.rs::settings_keys_match_types_ts` reste vert, d'ajouter cette cle a
l'interface `Settings` de `src/ipc/types.ts` :

```ts
'ai.providers': ProviderConfig[];
```

avec le type `ProviderConfig { id, kind, label, baseUrl, enabled, defaultModel }`.
L'interface n'a pas besoin d'ecrire cette cle via `settings_set` (gestion par les
commandes `provider_*`) ; il s'agit seulement de refleter le schema Rust.
