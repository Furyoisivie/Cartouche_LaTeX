# Construire et installer Cartouche sous Windows

Guide pas à pas pour Windows 11 (ou Windows 10 22H2), x64. Compter environ 45 minutes la première fois, dont l'essentiel en téléchargements et en première compilation Rust.

> Le code propre à Windows (Job Objects, `ReplaceFileW`, DXGI, Snap Layouts, options WebView2) n'a pas pu être compilé dans l'environnement de développement Linux : la première compilation sous Windows est aussi sa première vérification. En cas d'erreur de compilation Rust, copier le message complet : il s'agira d'une correction de quelques lignes.

## 1. Prérequis

Installer, dans cet ordre, en acceptant les options par défaut sauf mention contraire.

### 1.1 Visual Studio Build Tools 2022 (compilateur C++ MSVC)

1. Télécharger « Build Tools for Visual Studio 2022 » sur <https://visualstudio.microsoft.com/fr/downloads/> (section « Outils pour Visual Studio »).
2. Dans l'installeur, cocher la charge de travail **« Développement Desktop en C++ »**. Vérifier dans le volet de droite que sont cochés : « MSVC v143 - VS 2022 C++ x64/x86 build tools » et « Windows 11 SDK » (la version la plus récente).
3. Installer, puis redémarrer si demandé.

### 1.2 Rust (chaîne MSVC)

1. Télécharger `rustup-init.exe` sur <https://rustup.rs> et l'exécuter.
2. Choisir l'installation par défaut : la chaîne doit être **`x86_64-pc-windows-msvc`** (et non `gnu`).
3. Ouvrir un **nouveau** terminal PowerShell et vérifier :

   ```powershell
   rustc --version
   cargo --version
   rustup default
   ```

   `rustup default` doit afficher `stable-x86_64-pc-windows-msvc`. La version exacte (1.97.0) est imposée par `rust-toolchain.toml` et sera téléchargée automatiquement à la première commande `cargo` dans le dépôt.

### 1.3 Node.js 22

1. Télécharger l'installeur **LTS 22.x** (fichier `.msi`, x64) sur <https://nodejs.org/fr/download>.
2. Pendant l'installation, la case « Automatically install the necessary tools » peut rester décochée (les Build Tools sont déjà là).
3. Vérifier dans un nouveau terminal :

   ```powershell
   node --version   # v22.x
   npm --version
   ```

### 1.4 WebView2

Déjà présent sur Windows 11 et sur Windows 10 à jour (il est livré avec Edge). Pour vérifier : Paramètres > Applications > Applications installées, chercher « Microsoft Edge WebView2 Runtime ». S'il manque, installer le « Evergreen Bootstrapper » depuis <https://developer.microsoft.com/fr-fr/microsoft-edge/webview2/>. L'installeur de Cartouche l'installe aussi automatiquement s'il est absent.

### 1.5 Git

<https://git-scm.com/download/win>, options par défaut. Recommandé : laisser Git convertir les fins de ligne (« Checkout Windows-style, commit Unix-style »).

### 1.6 Distribution TeX (une au choix)

- **TeX Live 2026** (recommandé, inclut Perl donc latexmk fonctionne) : <https://tug.org/texlive/windows.html>, `install-tl-windows.exe`, schéma complet ou « medium » + collections `langfrench`, `latexextra`, `science`. S'installe dans `C:\texlive\2026`.
- **MiKTeX** : <https://miktex.org/download>, installation « pour moi seulement ». MiKTeX ne fournit pas Perl : Cartouche utilise alors sa recette directe sans latexmk (c'est attendu, voir la recette).

### 1.7 Facultatif

- **Ollama** (assistant IA local) : voir la section 5.
- **Claude Code** (terminal) : `npm install -g @anthropic-ai/claude-code`, puis `claude` une fois pour se connecter.

## 2. Récupérer le code

```powershell
cd $HOME\Documents
git clone <url-du-dépôt> cartouche
cd cartouche
```

Éviter un chemin très long ou synchronisé par OneDrive pour le dépôt lui-même (la compilation Rust crée des dizaines de milliers de fichiers dans `target\`).

## 3. Installer les dépendances JavaScript

```powershell
npm ci
```

`npm ci` installe exactement les versions de `package-lock.json`. Il ne doit afficher aucune erreur (des avertissements `deprecated` sont sans conséquence).

Vérification rapide facultative :

```powershell
npm run typecheck
npm test
```

Résultat attendu : `tsc` sans message, Vitest « 70 passed ».

## 4. Lancer en mode développement

```powershell
npm run tauri dev
```

- La première fois, Cargo télécharge et compile environ 500 crates : 5 à 15 minutes selon la machine. Les fois suivantes : quelques secondes.
- Vite démarre sur `http://localhost:1420`, puis la fenêtre Cartouche s'ouvre avec le **vrai** cœur Rust (pas le mode simulé).
- Les modifications du frontend (`src\`) sont rechargées à chaud ; une modification de `src-tauri\` recompile et relance l'application.
- Les outils de développement du WebView s'ouvrent avec F12 (build de débogage uniquement).

Mode simulé sans Rust (pour l'interface seule) : `npm run dev:mock`, puis ouvrir <http://localhost:1420> dans Edge.

Si la compilation Rust échoue, lancer d'abord, pour un message plus lisible :

```powershell
cargo check -p cartouche
```

## 5. Construire l'installeur

```powershell
npm run tauri build
```

Cette commande exécute `npm run build` (frontend, avec contrôle du budget de taille), puis compile le cœur en mode release (`lto = "fat"`, compter 5 à 10 minutes), puis produit les installeurs.

Les fichiers produits :

| Fichier | Emplacement |
|---|---|
| Installeur NSIS (recommandé) | `target\release\bundle\nsis\Cartouche_0.1.0_x64-setup.exe` |
| Installeur MSI | `target\release\bundle\msi\Cartouche_0.1.0_x64_fr-FR.msi` (et `_en-US.msi`) |
| Exécutable seul | `target\release\cartouche.exe` |

Pour ne produire que l'installeur NSIS (plus rapide, WiX non nécessaire) :

```powershell
npm run tauri build -- --bundles nsis
```

Remarques :
- La première construction MSI télécharge WiX 3 automatiquement ; si le téléchargement est bloqué, utiliser `--bundles nsis`.
- Les installeurs ne sont pas signés : SmartScreen affiche « Windows a protégé votre ordinateur ». Cliquer sur « Informations complémentaires » puis « Exécuter quand même ».

### Installer

1. Double-cliquer sur `Cartouche_0.1.0_x64-setup.exe`. Aucun droit administrateur n'est demandé : l'application s'installe dans `%LOCALAPPDATA%\Programs\Cartouche`.
2. Lancer Cartouche depuis le menu Démarrer. Au premier lancement, l'écran « Mise en route » détecte l'environnement.
3. Désinstaller : Paramètres > Applications > Cartouche > Désinstaller. Les réglages restent dans `%APPDATA%\fr.cartouche.app` et les journaux dans `%LOCALAPPDATA%\fr.cartouche.app\logs` (à supprimer à la main pour repartir de zéro).

## 6. Ollama et modèles recommandés

1. Installer Ollama : <https://ollama.com/download/windows> (`OllamaSetup.exe`). Il s'installe dans `%LOCALAPPDATA%\Programs\Ollama` et démarre en tâche de fond (icône dans la zone de notification).
2. Vérifier dans PowerShell :

   ```powershell
   ollama --version
   ollama list
   ```

3. Télécharger un modèle de chat selon la machine :

   | Machine | Modèle | Taille |
   |---|---|---|
   | Portable, 16 Go de RAM, GPU intégré | `ollama pull qwen3.5:4b` | 2,6 Go |
   | Bureau, GPU dédié de 8 Go ou plus | `ollama pull qwen3.5:9b` | 5,4 Go |

   Le téléchargement peut aussi se faire depuis Cartouche (panneau Assistant, « Télécharger qwen3.5:4b »), avec progression et annulation.
4. Facultatif (préparation de la complétion en ligne prévue en v1, non utilisée au MVP) : `ollama pull qwen2.5-coder:1.5b-base`.
5. Dans Cartouche, le panneau Assistant doit afficher le modèle dans le sélecteur, et la barre d'état « Ollama qwen3.5:… ». Si Ollama est arrêté, le panneau propose « Démarrer Ollama ».

## 7. Vérifier la détection de MiKTeX ou TeX Live

1. Dans un terminal, vérifier que la distribution est dans le PATH :

   ```powershell
   where.exe pdflatex
   where.exe latexmk
   where.exe perl
   ```

   TeX Live : les trois sont dans `C:\texlive\2026\bin\windows`. MiKTeX : `perl` est normalement introuvable.
2. Dans Cartouche : Aide > « Vérifier l'environnement » (relance la détection complète, `env_detect` forcé). Le tableau doit montrer :
   - TeX Live : « TeX Live 2026 », latexmk trouvé, « Perl pour latexmk » trouvé, moteurs pdflatex, xelatex, lualatex, synctex trouvé.
   - MiKTeX : « MiKTeX 25.x », ligne Perl « Perl introuvable : recette directe utilisée », réglage d'installation à la volée (Demander, Oui, Non).
3. Si rien n'est détecté alors que `where.exe` trouve les outils : fermer complètement Cartouche (le PATH est lu au démarrage) et le relancer ; sinon régler le dossier dans Réglages > Compilation > « Dossier des binaires TeX ».
4. Le journal du cœur est dans `%LOCALAPPDATA%\fr.cartouche.app\logs\` (utile pour tout rapport de problème).

## 8. Recette manuelle condensée

La liste complète est dans `docs/recette.md` ; voici l'essentiel, dans l'ordre, sur le build installé (release). Cocher au fur et à mesure.

**Fenêtre et Windows**
- [ ] Glisser la barre de titre déplace la fenêtre ; double-clic agrandit puis restaure ; survol de Fermer en rouge.
- [ ] Windows 11 : survoler le bouton Agrandir affiche le menu Snap Layouts, choisir une disposition l'applique.
- [ ] F5, F7, Ctrl+R, Ctrl+P, Ctrl+F, Ctrl+Shift+I, F12 : aucun comportement de navigateur (pas de rechargement, pas d'outils de développement), seule l'action Cartouche.
- [ ] Application ouverte, double-cliquer un `.tex` dans l'Explorateur (ou `cartouche.exe C:\chemin\rapport.tex`) : la fenêtre passe au premier plan et ouvre le fichier.
- [ ] Taille et position restaurées après fermeture ; aucune fenêtre de console n'apparaît pendant compilation, SyncTeX ou détection.
- [ ] Mise à l'échelle 125 % et 150 % : filets nets, règles PDF nettes.

**Clavier AZERTY**
- [ ] AltGr insère `~ # { [ | \ ^ @ ] }` et `€` dans l'éditeur, le terminal et l'assistant.
- [ ] Touches mortes : `^` puis `e` donne `ê` dans l'éditeur et le terminal.
- [ ] Les libellés affichent `Ctrl+²` pour le terminal.

**Fichiers**
- [ ] Ouvrir un fichier CP1252 (accents corrects, encodage affiché dans la barre d'état) et un fichier CRLF avec BOM (conservés à l'enregistrement).
- [ ] Modifier un fichier ouvert dans le Bloc-notes : bandeau de rechargement ; avec des modifications non enregistrées : bandeau de conflit, aucun écrasement sans action.
- [ ] Fermer puis rouvrir : onglets, scission, curseurs, page et zoom PDF restaurés.

**Compilation**
- [ ] TeX Live : F5 compile (« Compilé en … s »), F6, F8, Shift+F5 ; compilation automatique à l'enregistrement.
- [ ] Erreur volontaire (`\undefinedcommand`) : soulignement, Problèmes, F4, ancien PDF conservé avec le bandeau.
- [ ] Annuler pendant une compilation : aucun `pdflatex`, `perl` ou `latexmk` restant dans le Gestionnaire des tâches.
- [ ] MiKTeX sans Perl : la recette directe compile ; paquet manquant en mode « Demander » : invite puis reprise.

**PDF et SyncTeX**
- [ ] Recompiler en restant au milieu d'une page : pas de clignotement, pas de perte de position.
- [ ] Ctrl+Alt+J (SyncTeX avant) affiche le repère ; Ctrl+clic sur le PDF ramène l'éditeur à la bonne ligne.
- [ ] La page n'est jamais rognée sous la règle verticale (mode « Largeur du texte » et après un repère).

**Terminal**
- [ ] Boutons PowerShell, cmd : le terminal s'ouvre ; `echo é€` affiche les caractères correctement.
- [ ] Claude Code réel : Échap, Shift+Tab, Ctrl+C, redessin plein écran ; F5 et Ctrl+P restent à Cartouche.
- [ ] Un agent qui écrit dans un fichier ouvert : bandeau « Modifié sur le disque par claude », une seule compilation après la période de calme.
- [ ] `Get-Content` d'un gros fichier (10 Mo) : affichage en moins de 3 s, interface réactive.

**Assistant (Ollama)**
- [ ] Ollama non installé, arrêté, démarré : trois états distincts.
- [ ] Téléchargement d'un modèle avec progression puis annulation.
- [ ] Chat en flux avec accents et espaces insécables corrects (aucun « Ã© » ni « Â ») ; Échap arrête la génération.
- [ ] « Corriger avec l'IA » sur une erreur : diff, Alt+Y pour accepter, recompilation.

**Installeur**
- [ ] Installation sans droits administrateur, désinstallation propre ; taille de l'installeur NSIS (cible : 15 Mo au plus).

Noter chaque écart avec une capture et l'extrait du journal (`%LOCALAPPDATA%\fr.cartouche.app\logs\`).
