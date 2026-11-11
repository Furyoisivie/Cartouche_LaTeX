<div align="center">

# Cartouche

**IDE LaTeX de bureau pour Windows, pensé pour les rapports d'ingénieur.**

Éditeur, aperçu PDF synchronisé, terminal pour les agents de code et assistant IA local.
Cœur en Rust (Tauri 2), interface en SolidJS.

[![CI](https://github.com/Furyoisivie/Cartouche_LaTeX/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Furyoisivie/Cartouche_LaTeX/actions/workflows/ci.yml)
[![E2E Windows](https://github.com/Furyoisivie/Cartouche_LaTeX/actions/workflows/e2e-windows.yml/badge.svg)](https://github.com/Furyoisivie/Cartouche_LaTeX/actions/workflows/e2e-windows.yml)
[![License: GPL v3+](https://img.shields.io/badge/License-GPLv3%2B-blue.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%2B-0078D6?logo=windows&logoColor=white)](docs/BUILD_WINDOWS.md)
[![Rust](https://img.shields.io/badge/rust-1.95-orange?logo=rust&logoColor=white)](rust-toolchain.toml)
[![Tauri 2](https://img.shields.io/badge/Tauri-2.x-24C8DB?logo=tauri&logoColor=white)](https://tauri.app)
[![SolidJS](https://img.shields.io/badge/SolidJS-1.9-2C4F7C?logo=solid&logoColor=white)](https://www.solidjs.com)

![Cartouche, thème sombre](docs/screenshots/real-1440x900-dark.png)

</div>

---

## Sommaire

- [À propos](#à-propos)
- [Fonctionnalités](#fonctionnalités)
- [Captures](#captures)
- [Installation](#installation)
- [Construire depuis les sources](#construire-depuis-les-sources)
- [Tests et qualité](#tests-et-qualité)
- [Architecture](#architecture)
- [Documentation](#documentation)
- [Licence](#licence)

## À propos

Cartouche est un environnement d'édition LaTeX natif pour Windows, orienté rédaction de rapports longs
(mémoires, livrables techniques, thèses). Il combine :

- un **éditeur moderne** CodeMirror 6 avec coloration, complétion et scission de panneaux,
- un **moteur de compilation** qui détecte TeX Live, MiKTeX et Tectonic et pilote `latexmk`,
- un **aperçu PDF** basé sur PDF.js avec SyncTeX avant et inverse,
- un **terminal intégré** (ConPTY, xterm.js) pour piloter des agents de code (Ollama, Claude Code, Codex),
- un **assistant IA local** branché sur Ollama, avec contexte du fichier et des diagnostics.

Le cœur est écrit en Rust 2024 (`src-tauri`, workspace de crates `synctex`, `texlog`, `texmeta`) et exposé
à l'interface SolidJS via les commandes Tauri 2. L'installeur NSIS cible < 15 Mo et ne demande pas de
droits administrateur.

## Fonctionnalités

- **Éditeur** CodeMirror 6 : coloration LaTeX, repliement, complétion (commandes, environnements, `\ref`,
  `\cite`, chemins), scission, fil d'Ariane, encodages (UTF-8, UTF-16, CP1252) et fins de ligne conservés.
- **Compilation** : détection de TeX Live, MiKTeX et Tectonic ; recettes latexmk (pdfLaTeX, XeLaTeX,
  LuaLaTeX), recette directe sans Perl, compilation automatique, annulation propre, diagnostics fusionnés
  (soulignements, Problèmes, F4).
- **PDF** : visionneuse PDF.js sans clignotement à la recompilation, règles graduées en cm, SyncTeX avant
  et inverse (Ctrl+clic).
- **Projet** : racine détectée (commentaires magiques, inclusions), Structure, recherche et remplacement
  dans le projet, surveillance des écritures externes (agents) avec une seule recompilation.
- **Terminal** intégré (xterm.js, ConPTY) : PowerShell, cmd, Ollama, Claude Code, Codex.
- **Assistant** Ollama local : chat en flux, contexte du fichier et des erreurs, blocs de code appliqués
  en diff, « Corriger avec l'IA ».
- **Clavier** : profils TeXstudio et VS Code, AZERTY et AltGr respectés, palette de commandes
  (Ctrl+Shift+P), ouverture rapide (Ctrl+P).
- **Windows** : barre de titre intégrée avec Snap Layouts, accélérateurs du navigateur désactivés,
  instance unique, installeur NSIS sans droits administrateur.

## Captures

Dans [`docs/screenshots/`](docs/screenshots/) : les fichiers `real-*` viennent de l'application réelle,
les autres du mode simulé (`npm run dev:mock`).

## Installation

L'installeur NSIS est produit par la CI Windows (job `windows`) en tant qu'artefact `cartouche-nsis`.
Il s'installe par utilisateur, sans droits administrateur.

> **Prérequis d'exécution** : Windows 10/11 (WebView2 déjà fourni par le système à jour).
> Pour la partie IA : [Ollama](https://ollama.com) installé localement.

## Construire depuis les sources

Guide pas à pas Windows dans [`docs/BUILD_WINDOWS.md`](docs/BUILD_WINDOWS.md).

```powershell
# prérequis : Rust 1.95 (via rustup), Node 22, WebView2
npm ci
npm run tauri dev       # application réelle
npm run dev:mock        # interface seule, sans Rust (mode simulé)
npm run tauri build     # installeur NSIS dans target\release\bundle\nsis\
```

Un script `scripts/build.sh` (Git Bash sous Windows, Linux, macOS) automatise la chaîne complète :
vérification des prérequis, `npm ci` si nécessaire, puis build. Options utiles : `--test`, `--notices`,
`--debug`, `--dev`, `--mock` (interface seule, sans Rust), `--check` (vérifications seules).
Liste complète via `scripts/build.sh --help`.

## Tests et qualité

| Pile | Commande | Portée |
| --- | --- | --- |
| Rust | `cargo test --workspace` | tests unitaires + intégration des crates et de `src-tauri` |
| Rust (Linux CI) | `cargo test --workspace -- --include-ignored --skip perf_` | inclut les tests nécessitant une distribution TeX |
| Rust | `cargo fmt --all --check` et `cargo clippy --workspace --all-targets -- -D warnings` | format et lint stricts |
| Sécurité | `cargo deny check` | avis RustSec + licences + bans + sources |
| TypeScript | `npx tsc --noEmit` et `npm run lint` | typage et ESLint |
| JS | `npm test` (Vitest) | tests unitaires et contrat IPC contre `target/ipc-examples` |
| Fumée | `npm run build:mock && node scripts/smoke-mock.mjs` | boot du mode simulé dans Chrome/Edge |
| E2E Windows | workflow manuel `e2e-windows.yml` | `tauri-driver` + `msedgedriver` sur l'app réelle |

La CI ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) exécute toute la pile sous Linux
(Ubuntu + TeX Live minimal) et sous Windows (MSVC, tests `cfg(windows)`, installeur NSIS, budget 15 Mo).

Licences des dépendances : `npm run notices` régénère [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)
et `src-tauri/resources/licenses/`. La CI vérifie que le fichier est à jour.

## Architecture

```
.
├── src/                     # interface SolidJS (éditeur, aperçu PDF, terminal, chat)
├── src-tauri/               # application Tauri 2 (Rust)
│   └── src/
│       ├── compile/         # détection et pilotage de latexmk / Tectonic
│       ├── pty/             # ConPTY, Job Objects, terminaux intégrés
│       ├── ollama/          # client HTTP vers Ollama, streaming
│       ├── provider/        # abstraction fournisseurs d'IA (Palier 1b)
│       ├── synctex_svc/     # SyncTeX avant/inverse
│       ├── project/         # racine du projet, inclusions, Structure
│       └── ipc/             # commandes exposées au frontend
└── crates/
    ├── synctex/             # parseur SyncTeX
    ├── texlog/              # parseur des journaux LaTeX
    └── texmeta/             # métadonnées LaTeX (inclusions, racine)
```

## Documentation

- [`docs/BUILD_WINDOWS.md`](docs/BUILD_WINDOWS.md) — construire et empaqueter sous Windows.
- [`docs/integration_report.md`](docs/integration_report.md) — état de l'intégration.
- [`docs/recette.md`](docs/recette.md) — recette manuelle.
- [`docs/track_a_report.md`](docs/track_a_report.md), [`docs/track_b_report.md`](docs/track_b_report.md)
  — rapports des pistes A et B (abstraction fournisseur d'IA).
- [`docs/review_report.md`](docs/review_report.md) — revue.
- [`docs/contract_change_requests.md`](docs/contract_change_requests.md) — demandes d'évolution du contrat IPC.

## Licence

**GPL-3.0-or-later** — texte complet dans [`LICENSE`](LICENSE).

Composants tiers et polices IBM Plex (SIL Open Font License 1.1) :
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md), généré par `npm run notices` et embarqué dans l'installeur.
