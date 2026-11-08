# Recette manuelle de Cartouche (MVP)

Liste rédigée par Track B à partir des exigences marquées M au cahier des charges (§5, §6) et de la liste du §7.6. Chaque ligne se coche sur la machine de référence "Portable" (§6.1), build release Windows 11, sauf mention. Les durées se lisent dans le panneau "Développeur : Afficher les mesures" (palette, `dev.showMetrics`).

Convention : `[ ]` à faire, `[x]` conforme, `[!]` écart (noter le numéro de ticket à droite).

## 1. Fenêtre et Windows

- [ ] **WIN-01** Barre de titre HTML : glisser depuis les zones libres déplace la fenêtre ; double-clic agrandit puis restaure ; boutons 46 x 32 px ; survol de Fermer en `#C42B1C`.
- [ ] **WIN-02** Windows 11 : survoler le bouton Agrandir (`#win-max`) affiche le menu Snap Layouts ; choisir une disposition l'applique. Windows 10 : aucun menu, aucune erreur dans le journal.
- [ ] **WIN-03** Réglages, `window.nativeTitleBar = true`, redémarrer : décorations natives, menus dans une barre de 28 px, boutons HTML masqués. Revenir à `false` au redémarrage suivant.
- [ ] **WIN-04** Build release : F5, F7, Ctrl+R, Ctrl+P, Ctrl+F, Ctrl+Shift+I, Ctrl+=, F12, Ctrl+J ne déclenchent aucun comportement du navigateur (pas de rechargement, pas d'outils de développement, pas de zoom de page) et exécutent la commande Cartouche correspondante.
- [ ] **WIN-05** Application ouverte : lancer `cartouche.exe C:\x\rapport.tex` met la fenêtre au premier plan et ouvre le fichier (dans le projet courant ou en proposant d'ouvrir son dossier).
- [ ] **WIN-06** Mise à l'échelle 100, 125, 150 et 200 % : filets de 1 px nets, icônes nettes, graduations des règles PDF alignées sur les pixels physiques (zoom loupe Windows pour vérifier).
- [ ] **WIN-07** Taille et position restaurées après fermeture, y compris maximisé ; débrancher l'écran secondaire mémorisé : la fenêtre revient sur l'écran principal.
- [ ] **WIN-08** Compilation, SyncTeX, détection de l'environnement : aucune fenêtre de console n'apparaît, même brièvement.
- [ ] Windows 10 sans WebView2 : l'installeur NSIS télécharge le runtime (bootstrapper) puis l'application démarre.

## 2. Coque, dispositions, accessibilité

- [ ] **UI-01** Grille conforme à `mockup.html` à 1366 x 768 et 1440 x 900, thèmes clair et sombre (comparer avec `docs/screenshots/`).
- [ ] **UI-02** Glisser chaque séparateur jusqu'aux minimums : éditeur 360 px, PDF 280 px, assistant 260 px, barre latérale 160 px puis repli. Double-clic sur un séparateur : proportion par défaut.
- [ ] Assistant en colonne au-delà de 1400 px, en onglet du dock en dessous ; redimensionner autour de 1400 px ne fait pas clignoter la disposition (hystérésis de 40 px).
- [ ] **UI-04** Les 4 préréglages (Rédaction, Mise au point, Agent, Relecture) depuis le bouton Disposition et depuis la palette ; Agent place le terminal dans le dock.
- [ ] **UI-07** Contraste élevé Windows (`forced-colors: active`) : filets et anneaux de focus visibles, aucun texte invisible, diff lisible (préfixes `+` et `-` présents).
- [ ] **UI-09** Parcourir la table UX 7 : chaque état vide et chaque message apparaît avec son texte exact et son action (voir le scénario simulé pour la liste, section 9).
- [ ] **UI-10** Alt seul souligne les lettres des menus ; Alt+F ouvre Fichier ; sous 1200 px de large, les menus se replient en un bouton "Menu".
- [ ] **UI-11** Au démarrage, l'onglet Réseau des outils de développement (build de débogage) ne montre ni `pdfjs-dist`, ni `@xterm/*`, ni `markdown-it`, ni les Réglages avant leur premier affichage.
- [ ] Lecteur d'écran (NVDA) : fin de compilation annoncée ("Compilation réussie en 1,8 seconde"), titres de zones annoncés, palette navigable au clavier.

## 3. Clavier et AZERTY

- [ ] **KEY-03** Clavier AZERTY France : les libellés affichent `Ctrl+²` (terminal), `Alt+$`, et non leurs équivalents QWERTY ; basculer en QWERTY US (Win+Espace) met à jour les libellés après rechargement de la palette.
- [ ] **ED-17** AltGr+touche insère toujours `~ # { [ | \ ^ @ ] }` et `€` dans l'éditeur, le terminal, la palette et le composeur de l'assistant, même là où une combinaison Ctrl+Alt existe.
- [ ] Touches mortes : `^` puis `e` donne `ê`, `¨` puis `i` donne `ï`, dans l'éditeur et le terminal.
- [ ] Ctrl+A, Ctrl+Z, Ctrl+W, Ctrl+Q agissent sur la lettre imprimée (interprétation de KEY-03 décrite dans `src/keyboard/keymap.ts`) ; Ctrl+. (correction rapide) sur la touche `;` du clavier AZERTY.
- [ ] Accord Ctrl+M puis Ctrl+A en profil VS Code (attente de 1,5 s affichée dans la barre d'état).
- [ ] Éditeur de raccourcis : remapper F5, détecter le conflit, exporter puis importer le fichier JSON, réinitialiser.

## 4. Éditeur et fichiers

- [ ] **ED-18 / PERF-03** Fichier de 50 000 lignes : ouverture en moins de 400 ms, frappe fluide (p99 inférieur ou égal à 25 ms dans le panneau Mesures).
- [ ] Fichier CP1252 : accents lus correctement, encodage affiché dans la barre d'état, enregistrement sans conversion silencieuse.
- [ ] Fichier CRLF avec BOM : fins de ligne et BOM conservés à l'enregistrement, indicateur `CRLF` dans la barre d'état.
- [ ] Chemin de plus de 260 caractères : ouverture, enregistrement, compilation.
- [ ] Projet dans un dossier OneDrive (fichiers "à la demande") : ouverture sans blocage, modifications externes détectées.
- [ ] Modification externe (Bloc-notes) d'un fichier propre : rechargement avec bandeau ; d'un fichier modifié : bandeau de conflit, Fusionner et Comparer fonctionnent, aucun écrasement sans action explicite.
- [ ] **PRJ-08** Fermer puis rouvrir : onglets, groupe actif, scission, curseurs, défilement, page et zoom PDF, profils de terminal restaurés.

## 5. Compilation et TeX

- [ ] TeX Live 2026 : latexmk pdfLaTeX, XeLaTeX, LuaLaTeX ; F5, F6, F8, Shift+F5 ; compilation automatique `onSave` puis `idle`.
- [ ] **TEX-07** MiKTeX, mode "Demander" : un paquet manquant ouvre l'invite, l'installation progresse dans la barre d'état, la compilation reprend. Mode "Oui" : installation silencieuse signalée. Mode "Non" : blocage détecté et compilation arrêtée avec le message prévu.
- [ ] MiKTeX sans Perl : la ligne d'environnement affiche "Perl introuvable : recette directe utilisée" et la recette directe compile.
- [ ] Tectonic seul (aucune distribution) : téléchargement depuis l'onboarding, compilation, SyncTeX par l'index natif.
- [ ] **TEX-05** Onboarding, liste d'environnement conforme à la planche 2 de `mockup_states.html` (composant, état, détail, action).
- [ ] Annulation pendant une compilation : aucun processus `pdflatex`, `perl` ou `latexmk` résiduel (Gestionnaire des tâches).

## 6. PDF et SyncTeX

- [ ] **PDF-01** Pages visibles plus une de part et d'autre, rendu net au zoom et au facteur d'échelle, plafond `pdf.maxDevicePixelRatio` respecté.
- [ ] **PDF-02** Recompiler en restant au milieu de la page 7 : aucun clignotement, aucune perte de position.
- [ ] **PDF-05** Règles graduées : origine au coin supérieur gauche de la page sous le pointeur, graduations au mm, repère de dimension SyncTeX ; Ctrl+Maj+clic copie "x = 4,21 cm, y = 9,63 cm".
- [ ] SyncTeX avant (Ctrl+Alt+J ou F5 avec suivi du curseur) et inverse (Ctrl+clic) sur un projet multi-fichiers et un PDF de 200 pages ; **PERF-09** médiane inférieure ou égale à 10 ms.
- [ ] PDF de 30 Mo : ouverture progressive (requêtes `Range`).

## 7. Terminal

- [ ] **TRM-03** PowerShell : `echo é€` affiche les caractères correctement (UTF-8).
- [ ] **TRM-07** Claude Code réel : Échap, Shift+Tab, Ctrl+C, redessin plein écran ; Codex réel : même vérification. F5, Ctrl+P, Ctrl+² restent à l'application, toutes les autres touches vont au processus.
- [ ] **TRM-11 / PERF-12** `Get-Content` d'un fichier de 10 Mio : affichage en moins de 3 s, interface réactive.
- [ ] Liens `fichier.tex:42` cliquables (Ctrl+clic) avec chemins contenant espaces et accents.
- [ ] Recharger le webview (build de débogage) : les sessions se rattachent sans perte.
- [ ] Écriture par un agent dans le terminal : bandeau "Modifié sur le disque par claude", barre de gouttière, une seule compilation `external` après la période de calme.

## 8. Assistant (Ollama)

- [ ] Ollama non installé, installé mais arrêté, démarré : trois états distincts avec leurs actions.
- [ ] Téléchargement d'un modèle avec progression et annulation.
- [ ] Chat en flux, Échap arrête la génération, contexte dépassé signalé avec la troncature.
- [ ] "Corriger avec l'IA" sur une erreur : diff en ligne, Accepter (Alt+Y) puis recompilation.
- [ ] **PERF-10** Premier jeton : surcoût de l'application inférieur ou égal à 30 ms.

## 9. Budgets de performance

| Budget | Cible | Mesure | Valeur | Conforme |
|---|---|---|---|---|
| PERF-01 | médiane de 10 démarrages inférieure ou égale à 600 ms, p90 inférieur ou égal à 900 ms | `scripts/perf-startup.ps1` | | [ ] |
| PERF-02 | premier rendu inférieur ou égal à 350 ms | marque `firstPaint` | | [ ] |
| PERF-03 | p99 inférieur ou égal à 16 ms (2 000 lignes), 25 ms (50 000 lignes) | panneau Mesures | | [ ] |
| PERF-04 | surcoût compilation vers PDF inférieur ou égal à 250 ms | `compile.lastOverheadMs` | | [ ] |
| PERF-06 | RAM au repos : cœur inférieur ou égal à 60 Mo | `MetricsSnapshot.memory` et Gestionnaire des tâches | | [ ] |
| PERF-07 | installeur inférieur ou égal à 15 Mo | artefact CI | | [ ] |
| PERF-08 | JS initial inférieur ou égal à 250 Ko gzip | `npm run build` (actuellement 234,8 Ko) | 234,8 Ko | [x] |
| PERF-09 | SyncTeX médiane inférieure ou égale à 10 ms | `MetricsSnapshot.synctex` | | [ ] |
| PERF-11 | projet de 2 000 fichiers : `ProjectInfo` 300 ms, arbre 800 ms | marques `projectInfo`, `fileTreeRendered` | | [ ] |

## 10. Vérification rapide en mode simulé

Sans Rust ni TeX : `npm run build:mock && npm run preview:mock`, puis ouvrir `http://127.0.0.1:4173/?scenario=<nom>` avec `compileSuccess`, `compileFailure`, `noTex`, `ollamaOffline`, `ollamaNotInstalled`, `agentWrites`, `miktexInstall`, `firstRun`, `welcome`, `untrusted`, `noModel`, `compileStalled` (combinables par des virgules). `node scripts/smoke-mock.mjs` exécute la fumée automatisée (`--shots` régénère les captures).
