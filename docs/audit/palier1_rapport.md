<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Palier 1 : abstraction fournisseur (clôture)

Objectif (du diagnostic Phase 1) : sortir du mono-fournisseur Ollama et permettre de brancher,
derrière une interface commune, des modèles locaux et distants, sans dépendre d'un fournisseur
unique et sans régresser le chat Ollama existant. Fait en deux sous-paliers.

## Palier 1a (couche, commité)
- `secrets/` : `SecretStore` + `KeyringStore` (Windows Credential Manager via keyring, backends
  natifs sans dbus) + `MemoryStore` pour les tests. Les clés API ne sont jamais en clair ni
  journalisées.
- `provider/` : `ProviderConfig`/`ProviderKind`, détection « distant » (egress), lecteur SSE
  partagé (annulation, UTF-8 multi-octets coupé entre paquets), client compatible OpenAI et
  connecteur Anthropic.

## Palier 1b (branchement, commité)
- Coeur (Track A) : 5 commandes `provider_*`, `ProviderManager` (liste persistée dans
  `ai.providers`, sans clé ; clés dans le trousseau), routage de `ai_chat_start` par `providerId`
  (chemin Ollama local inchangé), coalescence 16 ms extraite et partagée (`ChatCoalescer`),
  `SecretStore` injecté dans `Core`.
- Interface (Track B) : section « Fournisseurs d'IA » dans les réglages (ajout, édition, clé API
  masquée jamais réaffichée, bouton « Tester »), sélecteur de fournisseur dans le chat, indicateur
  et consentement avant tout envoi distant (mémorisé par fournisseur).

## Vérifications (Linux)
- Rust : `cargo test --workspace` 215 OK, dont `ipc_contract` (contrat 70 commandes aligné des deux
  côtés) ; clippy `-D warnings`, fmt, `cargo deny check` (tout ok), avis de tiers à jour.
- Interface : `tsc`, eslint, Vitest 78 OK, `npm run build` 237,6 Ko gzip (budget 250).
- Revue ciblée : la clé ne quitte jamais le trousseau, n'est ni renvoyée ni journalisée ; aucun
  appel distant au démarrage ou au sondage ; le garde-fou d'egress bloque le premier envoi distant
  tant que l'utilisateur n'a pas confirmé.

## À valider sur la machine de l'utilisateur (hors de ce bac à sable)
- Windows : compilation réelle du code `cfg(windows)` et stockage effectif dans le Credential
  Manager (via la CI Windows ou un build local).
- Un vrai endpoint distant (OpenAI, Anthropic, LM Studio) et un vrai Ollama pour un essai de bout
  en bout avec de vraies clés.

## Suite proposée
- Palier 2 : base de connaissances (SQLite FTS5 + sqlite-vec), ingestion des `.cwl`, de la doc des
  paquets et des `.sty` de l'utilisateur, embeddings via Ollama.
