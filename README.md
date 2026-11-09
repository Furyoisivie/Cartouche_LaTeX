# Cartouche

IDE LaTeX de bureau pour Windows, pensé pour les rapports d'ingénieur : éditeur, aperçu PDF synchronisé, terminal pour les agents de code et assistant IA local (Ollama). Cœur en Rust (Tauri 2), interface en SolidJS.

![Cartouche, thème sombre](docs/screenshots/real-1440x900-dark.png)

## Fonctionnalités du MVP

- **Éditeur** CodeMirror 6 : coloration LaTeX, repliement, complétion (commandes, environnements, `\ref`, `\cite`, chemins), scission, fil d'Ariane, encodages (UTF-8, UTF-16, CP1252) et fins de ligne conservés.
- **Compilation** : détection de TeX Live, MiKTeX et Tectonic ; recettes latexmk (pdfLaTeX, XeLaTeX, LuaLaTeX), recette directe sans Perl, compilation automatique, annulation propre, diagnostics fusionnés (soulignements, Problèmes, F4).
- **PDF** : visionneuse PDF.js sans clignotement à la recompilation, règles graduées en cm, SyncTeX avant et inverse (Ctrl+clic).
- **Projet** : racine détectée (commentaires magiques, inclusions), Structure, recherche et remplacement dans le projet, surveillance des écritures externes (agents) avec une seule recompilation.
- **Terminal** intégré (xterm.js, ConPTY) : PowerShell, cmd, Ollama, Claude Code, Codex.
- **Assistant** Ollama local : chat en flux, contexte du fichier et des erreurs, blocs de code appliqués en diff, « Corriger avec l'IA ».
- **Clavier** : profils TeXstudio et VS Code, AZERTY et AltGr respectés, palette de commandes (Ctrl+Shift+P), ouverture rapide (Ctrl+P).
- **Windows** : barre de titre intégrée avec Snap Layouts, accélérateurs du navigateur désactivés, instance unique, installeur NSIS sans droits administrateur.

## Captures

Dans [`docs/screenshots/`](docs/screenshots/) : les fichiers `real-*` viennent de l'application réelle, les autres du mode simulé (`npm run dev:mock`).

## Construire

- Script automatique (Git Bash sous Windows, Linux, macOS) : `scripts/build.sh` vérifie les prérequis, lance `npm ci` si besoin puis construit l'installeur NSIS. Options utiles : `--test` (vérifications avant le build), `--notices` (avis de licence), `--debug`, `--dev`, `--mock` (interface seule, sans Rust), `--check` (vérifications seules). Liste complète : `scripts/build.sh --help`.
- Windows (cible principale) : guide pas à pas dans [`docs/BUILD_WINDOWS.md`](docs/BUILD_WINDOWS.md) (prérequis, `npm ci`, `npm run tauri dev`, `npm run tauri build`, Ollama, recette).
- Développement de l'interface sans Rust : `npm ci` puis `npm run dev:mock`.
- Tests : `cargo test --workspace`, `npm test`, `npm run build:mock` puis `node scripts/smoke-mock.mjs` (le script démarre lui-même `vite preview` et trouve Chrome ou Edge ; `CHROME=` pour un autre chemin).
- CI : `.github/workflows/ci.yml` (Linux et Windows) ; E2E de l'application réelle sous Windows : `.github/workflows/e2e-windows.yml` (lancement manuel).
- Avis de licence : `npm run notices` régénère `THIRD_PARTY_NOTICES.md` et `src-tauri/resources/licenses/`.

Documentation de projet : [`docs/integration_report.md`](docs/integration_report.md) (état de l'intégration), [`docs/recette.md`](docs/recette.md) (recette manuelle), [`docs/track_a_report.md`](docs/track_a_report.md) et [`docs/track_b_report.md`](docs/track_b_report.md).

## Licence

GPL-3.0-or-later : texte complet dans [`LICENSE`](LICENSE). Composants tiers et polices IBM Plex (SIL Open Font License 1.1) : [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md), généré par `npm run notices` et embarqué dans l'installeur.
