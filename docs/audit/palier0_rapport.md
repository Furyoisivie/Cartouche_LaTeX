<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Palier 0 : prerequis (observabilite, CI de securite, validation Windows)

Suite du diagnostic (`docs/audit/phase1_diagnostic.md`). Decision retenue : infrastructure d'audit
**externe au binaire**, demarrage par le Palier 0. Principe : changements **additifs**, aucune
fonctionnalite operationnelle modifiee sans raison technique.

## P0.1 Observabilite structuree (tracing)

Constat : le code emet presque tout via `tauri-plugin-log` (1 appel `log::`, 4 `tracing::`, aucun
collecteur `tracing` cable). Le plugin possede le logger global `log` et la rotation de fichiers.

Choix : ajout d'un collecteur `tracing-subscriber` **sans toucher** au plugin de log.
- Nouvelle dependance : `tracing-subscriber` (features `env-filter`, `json`), cote `src-tauri`.
- `app.rs` : fonction `init_tracing()` appelee en tete de `run()`.
  - Filtrage par module via la variable d'environnement `CARTOUCHE_LOG` (defaut « info »).
  - Sortie JSON si `CARTOUCHE_LOG_JSON` est definie, sinon format texte, vers stderr.
  - `try_init` : sans effet si un collecteur existe deja (tests), donc jamais de panique.
- Pourquoi additif : `tauri-plugin-log` (global `log`) et `tracing-subscriber` (global `tracing`)
  occupent deux emplacements distincts ; aucun pont `log`->`tracing` n'est installe, donc aucune
  double journalisation ni conflit de logger global. Le comportement de journalisation existant
  (capture `log`, fichiers, rotation) est inchange.
- Limite assumee : `tracing::` et `log::` vont dans deux puits distincts. C'est suffisant pour un
  binaire dont l'audit lourd est externe ; l'unification pourra se faire plus tard si besoin.

## P0.2 CI de securite (cargo deny, bloquant)

Constat : la CI ne verifiait que les licences (`cargo deny check licenses`). Les avis de securite
n'etaient pas controles. Un scan manuel a revele **uniquement des avis « unmaintained »** (crates
non maintenues), aucune vulnerabilite exploitable :
- `RUSTSEC-2024-0370` : proc-macro-error (transitif, tres repandu).
- `RUSTSEC-2026-0370/0371/0372` : zbus_names, zvariant, zvariant_derive (chaine D-Bus, **Linux
  uniquement**, via tauri-plugin-opener et tauri-plugin-single-instance ; absente de la cible
  Windows distribuee). Pas de correctif amont.

Choix de politique dans `deny.toml`, conforme a l'exigence de distinguer les failles exploitables
des simples avertissements :
- `yanked = "deny"`.
- `unmaintained = "workspace"` : une crate non maintenue ne bloque que si Cartouche en depend
  **directement** ; les avis purement transitifs ci-dessus n'echouent plus. Cette politique couvre
  les quatre avis d'un coup et reste valable si la liste evolue, contrairement a une liste d'ID figee.
- Les **vulnerabilites** gardent le comportement par defaut (deny) : elles font echouer la CI.

CI (`.github/workflows/ci.yml`, job Linux) : l'etape cargo-deny passe de `check licenses` a `check`
(advisories + bans + licenses + sources), **bloquante**. La verification `advisories` interroge la
base RustSec, la meme que `cargo audit` : elle sert de passerelle unique anti-vulnerabilites, sans
dedoubler le temps de CI. `cargo audit` pourra etre ajoute dans le harnais d'audit externe.

Verification locale : `cargo deny check` renvoie « advisories ok, bans ok, licenses ok, sources ok ».

## P0.3 Validation du code Windows

La CI possede deja un job `windows-latest` qui compile et teste le code `cfg(windows)` (cargo check
toutes cibles, clippy, tests dont `pty_smoke` ConPTY et chemins longs, build de l'installeur NSIS).
C'est le mecanisme de validation ; il ne peut tourner que sur GitHub (la cible MSVC n'est pas
installable dans ce bac a sable). Les declencheurs couvrent `main`, `master` et les branches
`track-*`. Action attendue cote utilisateur : pousser le depot sur GitHub pour declencher ce job,
premiere validation reelle du code Windows.

## Verifications et impacts

- `tracing-subscriber` ajoute des crates a l'arbre : `THIRD_PARTY_NOTICES.md` regenere
  (`npm run notices`) pour que l'etape CI `gen-notices --check` reste verte ; licences revues par
  `cargo deny check licenses`.
- Non modifie : contrat IPC, logique metier, frontend. Changement limite a l'observabilite, a la
  configuration de securite et a la CI.

## Reste a faire (hors Palier 0)
- Pousser sur GitHub et lire le premier run du job Windows (P0.3).
- Palier 1 : abstraction `Provider` (Ollama + endpoint compatible OpenAI).
