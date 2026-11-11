<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Palier 1 : validation sur machine réelle (P1-1 à P1-5)

Date : 2026-11-11. Machine : Windows 11 Education 10.0.26200. Toolchain :
Rust 1.97.0 x86_64-pc-windows-msvc, Node v25.9.0. Ollama 127.0.0.1:11434
installé avec 5 modèles locaux. Validation menée en deux temps : d'abord
par tests d'intégration automatisés (fichier
`src-tauri/tests/provider_real.rs`, `#[ignore]` par défaut), puis par essai
réel de l'assistant 1c dans `npm run tauri dev`.

## Trou corrigé en cours de route : P0.3 incomplet

Avant toute validation Palier 1, le lancement de l'application échouait
avec une panic systématique :

    thread 'main' panicked at src-tauri\src\app.rs:174:10:
    construction de l'application Tauri:
    PluginInitialization("log", "attempted to set a logger after the
    logging system was already initialized")

Cause : `tracing-subscriber` 0.3 active par défaut la feature `tracing-log`,
qui installe un pont log->tracing via `LogTracer::init()` au `try_init()` du
subscriber. Un `log::Logger` global était donc déjà en place quand
`tauri-plugin-log` tentait à son tour d'installer le sien. Le rapport P0
avait prévu le point mais l'avait mal tranché.

Correction (commit `19755a7`) : désactiver la feature `tracing-log` sur
`tracing-subscriber` (`default-features = false`, features réactivées :
`env-filter`, `json`, `fmt`, `ansi`, `std`, `smallvec`). Avis de tiers
régénérés (tracing-log 0.2.0 retiré de l'arbre).

**Enseignement pour P0.3** : la CI windows-latest validait la compilation
et la production de l'installeur, mais pas le démarrage du binaire. À
combler par un test de fumée qui lance `cartouche.exe` et vérifie qu'il
reste vivant quelques secondes avant d'envoyer un signal de fermeture.

## Résultats P1 par scénario

| Scénario | Mode | Résultat |
|---|---|---|
| P1-1 : `KeyringStore` roundtrip Windows Credential Manager | Test automatisé `credential_manager_roundtrip` | OK en 0,07 s. `set`, `get`, `has` et `delete` conformes ; `cmdkey /list` voit bien le service `fr.cartouche.app`. Nettoyage propre. |
| P1-2 : Ollama local réel (`/api/tags` + `/api/chat`) | Test automatisé `ollama_local_tags_and_chat` | OK en 21,7 s. 5 modèles détectés ; modèle choisi : `qwen3.5:4b` ; flux terminé sur `done:true`. Le délai inclut le premier chargement du modèle en VRAM. |
| P1-3 : OpenAI | Essai réel 1c (non effectué dans cette passe) | Reporté. Le parcours Palier 1c est identique à celui d'Anthropic ; sera couvert au prochain essai. |
| P1-4 : Anthropic réel via l'assistant 1c | Essai manuel dans `tauri dev` | OK. Clic « Connecter Anthropic » → dashboard ouvert dans le navigateur → clé collée dans le dialogue masqué → `provider_models` OK → carte « Compte Anthropic associé » affichée → clé stockée dans le trousseau. |
| P1-5 : rapport | ce document | OK. |

## Palier 1c en bonus (livré en même temps que la validation)

Spec : `docs/audit/palier1c_spec.md`. Implémentation :
- `src/settings/QuickConnect.tsx` : deux cartes OpenAI et Anthropic, logique
  de connexion/déconnexion/revérification avec rollback de la clé si le
  test échoue.
- `src/settings/ProvidersSection.tsx` : intégration en tête de la section.
- `src/components/Dialog.tsx` : nouvelle fonction `secretDialog` (input
  `type="password"`, autocomplete off) pour la saisie de clé.
- `src/styles/components.css` : styles `.qc-*`.

Contrat IPC inchangé (aucune nouvelle commande). Le parcours réutilise
`provider_upsert`, `provider_set_key`, `provider_models` et
`provider_remove`.

## Vérifications déterministes

- `cargo check --workspace --all-targets` : OK.
- `cargo clippy --workspace --all-targets -- -D warnings` : OK.
- `cargo test --workspace` : 213 passes / 0 échec / 5 ignorés (TeX).
- `cargo test --test provider_real -- --ignored` (P1-1 et P1-2 seulement,
  distants non exécutés par ce run) : 2/2.
- `npx tsc --noEmit`, `npm run lint`, `npx vitest run` (83/83),
  `npm run build` (238,1 Ko gzip) : OK.
- `node scripts/gen-notices.mjs --check` : OK (régénéré après le fix
  log/tracing).

## Reste à faire au Palier 1 / 1c

1. P1-3 : refaire un essai réel OpenAI via l'assistant 1c (parcours
   identique à Anthropic).
2. Corriger le trou de P0.3 : test de fumée « cartouche.exe démarre et
   reste vivant N secondes » dans la CI Windows (job `windows-latest` ou
   workflow dédié).

Une fois ces deux points verrouillés, la feuille de route reprend au
Palier 2 (base de connaissances).
