<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Palier 0, P0.3 : validation du code Windows (première exécution réelle)

Date : 2026-11-11. Machine : Windows 11 Education 10.0.26200, Rust 1.97.0
x86_64-pc-windows-msvc, Node v25.9.0, npm 11.12.1. Commit validé : `8cb2add`
(unification `main`/`master` après merge).

Point P0.3 du rapport de Palier 0 : « premiere validation reelle du code
Windows ». Historique : le bac a sable d'audit ne pouvait pas installer la
cible MSVC, donc `cfg(windows)` (`ReplaceFileW`, DXGI, job objects, ConPTY,
WebView2) n'avait jamais ete compile ni teste. Cette execution comble la
derniere case du rapport Palier 0.

## Methode

Reproduction locale, en PowerShell, des etapes du job `windows` de
`.github/workflows/ci.yml`. Les resultats cites sont ceux des sorties
deterministes des outils, pas d'une relecture.

## Resultats

| Etape | Commande | Resultat |
|---|---|---|
| Compilation complete | `cargo check --workspace --all-targets` | `Finished dev profile in 6m 42s`, exit 0. Aucune erreur de compilation sur le code `cfg(windows)`. |
| Lint strict | `cargo clippy --workspace --all-targets -- -D warnings` | `Finished dev profile in 21s`, exit 0. Aucun avertissement. |
| Tests Rust | `cargo test --workspace` | 213 passes, 0 echec, 5 ignores (tests ayant besoin d'une distribution TeX, voir CI Linux). Dont `pty_smoke` (ConPTY, `chcp 65001`), chemins longs sans `\\?\` (FS-11), ecritures ReplaceFileW et routage fournisseur. |
| TypeScript | `npx tsc --noEmit` | exit 0. |
| ESLint | `npm run lint` | exit 0. |
| Vitest | `npx vitest run` | 83 passes, 0 echec. |
| Build frontend | `npm run build` | 238,1 Ko gzip pour le graphe initial (budget 250 Ko), 37 chunks `freezePrototype` verifies sous Chromium, exit 0. |
| Build mode simule | `npm run build:mock` | 238,3 Ko gzip, exit 0. |
| Avis de tiers | `node scripts/gen-notices.mjs --check` | 349 crates, 44 paquets npm, 836 Kio, exit 0. |
| Installeur NSIS | `npm run tauri build -- --bundles nsis` | `Cartouche_0.1.0_x64-setup.exe`, **8,38 Mo** (budget CI : 15 Mo), exit 0. |

Critere d'acceptation P0.3 (`palier0_rapport.md` section P0.3) : « job
windows-latest vert, installeur NSIS produit ». Atteint localement sur
machine reelle.

## Anomalies constatees et traitement

1. **Fixtures de test corrompues par OneDrive (hors code source).** Le dossier
   de travail est dans un repertoire OneDrive synchronise. OneDrive avait cree
   des copies mojibake des fichiers accentues :
   - `src-tauri/tests/fixtures/projects/spaces dir/M├®moire 2026.tex`
   - `crates/texmeta/tests/fixtures/inclusions/M├®moire 2026/`

   Ces doublons etaient non suivis par Git (`??` en status). Ils sont copies
   avec le reste des fixtures par `copy_dir` dans `tests/common/mod.rs`, ce
   qui fait echouer `paths_with_spaces_accents_and_long_names`
   (`tests/fs_conflict.rs:126`) par ambiguite de racine de projet.

   Correction : suppression des doublons locaux. Le test passe. **Aucune
   modification du depot** : Git ne voyait pas ces fichiers.

   Note : fragilite environnementale, independante de P0.3. A traiter
   ailleurs si l'on veut rendre les tests robustes au stockage OneDrive
   (mentionne pour trace).

2. **Avertissements `linker_messages`.** Le linker MSVC francophone
   (`link.exe`) ecrit sur stdout des lignes « Creation de la bibliotheque... »
   que rustc 1.95+ remonte via le nouveau lint `linker_messages`. Un
   avertissement par cible linkee (lib, bin, chaque executable de test).

   Observation : ces avertissements apparaissent au moment du linking final.
   `cargo check` et `cargo clippy` s'arretent avant le linking, donc
   `cargo clippy -D warnings` n'est pas affecte. `cargo test` et
   `cargo tauri build` compilent sans erreur malgre les avertissements. La CI
   ne les convertit pas en erreur (pas de `RUSTFLAGS=-D warnings`), donc elle
   reste verte.

   Non bloquant. Un suivi distinct peut desactiver le lint via
   `[workspace.lints.rust] linker_messages = "allow"` si l'on veut un log de
   build propre. Pas fait dans cette etape pour rester additif.

## Conclusion

P0.3 clos. Le code `cfg(windows)` compile, passe la revue clippy, passe la
suite de tests et produit l'installeur NSIS sous 15 Mo. La CI GitHub
`windows-latest` (job `windows` de `ci.yml`) reproduit exactement ces etapes
sur un runner neuf ; le pousser confirme la validation hors environnement
OneDrive.

## Suite

Palier 1, validation sur machine reelle : derouler `docs/recette.md` pour les
fournisseurs (clef dans Windows Credential Manager, chat contre un vrai
endpoint OpenAI/Anthropic/LM Studio, chat Ollama local).
