// SPDX-License-Identifier: GPL-3.0-or-later
// Description des réglages pour l'écran Réglages (SET-03) : catégorie, libellé, description, contrôle.
import type { Settings } from '../ipc/types';

export type CategoryId = 'appearance' | 'editor' | 'compile' | 'pdf' | 'terminal' | 'ai' | 'providers' | 'agents' | 'keys' | 'kb' | 'advanced';
export const CATEGORIES: { id: CategoryId; label: string; v1?: boolean }[] = [
  { id: 'appearance', label: 'Apparence' },
  { id: 'editor', label: 'Éditeur' },
  { id: 'compile', label: 'Compilation' },
  { id: 'pdf', label: 'Visionneuse PDF' },
  { id: 'terminal', label: 'Terminal' },
  { id: 'ai', label: 'IA locale' },
  { id: 'providers', label: "Fournisseurs d'IA" },
  { id: 'agents', label: 'Agents', v1: true },
  { id: 'keys', label: 'Raccourcis' },
  { id: 'kb', label: 'Base de connaissances', v1: true },
  { id: 'advanced', label: 'Avancé' },
];

type Key = keyof Settings;
export type Control =
  | { kind: 'select'; options: { value: string; label: string }[] }
  | { kind: 'bool' }
  | { kind: 'number'; min: number; max: number; step?: number; unit?: string }
  | { kind: 'text'; mono?: boolean; placeholder?: string; nullable?: boolean }
  | { kind: 'json' };

export interface SettingDef { key: Key; cat: CategoryId; label: string; desc?: string; control: Control; restart?: boolean; }

const sel = (...o: [string, string][]): Control => ({ kind: 'select', options: o.map(([value, label]) => ({ value, label })) });
const num = (min: number, max: number, unit?: string, step?: number): Control => ({ kind: 'number', min, max, unit, step });
const bool: Control = { kind: 'bool' };

export const SETTINGS: SettingDef[] = [
  { key: 'appearance.theme', cat: 'appearance', label: 'Thème', desc: 'Système suit le réglage de Windows en direct.', control: sel(['system', 'Système'], ['light', 'Clair'], ['dark', 'Sombre']) },
  { key: 'appearance.density', cat: 'appearance', label: 'Densité', desc: 'Compacte : lignes de 22 px. Confort : lignes de 26 px.', control: sel(['compact', 'Compacte'], ['comfort', 'Confort']) },
  { key: 'appearance.uiScale', cat: 'appearance', label: "Échelle de l'interface", desc: 'Vide : suit la mise à l\'échelle de Windows. De 0,9 à 2,0.', control: { kind: 'number', min: 0.9, max: 2, step: 0.1 } },
  { key: 'appearance.reduceMotion', cat: 'appearance', label: 'Réduire les animations', desc: 'Supprime les défilements doux, le fondu du repère SyncTeX et l\'anneau tournant.', control: sel(['system', 'Selon Windows'], ['on', 'Oui'], ['off', 'Non']) },
  { key: 'window.nativeTitleBar', cat: 'appearance', label: 'Barre de titre native', desc: 'Rétablit les décorations Windows et place les menus dans une barre de 28 px. Pris en compte au redémarrage.', control: bool, restart: true },
  { key: 'editor.fontFamily', cat: 'editor', label: 'Police', control: { kind: 'text' } },
  { key: 'editor.fontSize', cat: 'editor', label: 'Taille de police', control: num(8, 32, 'px') },
  { key: 'editor.lineHeight', cat: 'editor', label: 'Interligne', control: num(1, 2.5, undefined, 0.02) },
  { key: 'editor.tabSize', cat: 'editor', label: "Largeur d'indentation", control: num(1, 8, 'espaces') },
  { key: 'editor.insertSpaces', cat: 'editor', label: 'Indenter avec des espaces', control: bool },
  { key: 'editor.wordWrap', cat: 'editor', label: 'Retour à la ligne automatique', desc: 'Indentation de continuation alignée sur celle de la ligne.', control: bool },
  { key: 'editor.ligatures', cat: 'editor', label: 'Ligatures', desc: 'Désactivées par défaut : les ligatures de -- et --- trompent en LaTeX.', control: bool },
  { key: 'editor.autoSave', cat: 'editor', label: 'Enregistrement automatique', control: sel(['off', 'Désactivé'], ['onFocusChange', 'À la perte du focus'], ['afterDelay', 'Après un délai']) },
  { key: 'editor.autoSaveDelayMs', cat: 'editor', label: "Délai d'enregistrement automatique", control: num(200, 10000, 'ms', 100) },
  { key: 'editor.newFileEol', cat: 'editor', label: 'Fin de ligne des nouveaux fichiers', desc: 'Les fichiers existants gardent leur style.', control: sel(['lf', 'LF'], ['crlf', 'CRLF']) },
  { key: 'editor.newFileEncoding', cat: 'editor', label: 'Encodage des nouveaux fichiers', control: sel(['utf-8', 'UTF-8'], ['utf-8-bom', 'UTF-8 avec BOM']) },
  { key: 'editor.trimTrailingWhitespace', cat: 'editor', label: 'Supprimer les espaces en fin de ligne', control: bool },
  { key: 'compile.recipe', cat: 'compile', label: 'Recette par défaut', desc: 'Utilisée sauf si un commentaire % !TeX program en impose une autre.', control: sel(['latexmkPdf', 'latexmk, pdfLaTeX'], ['latexmkXe', 'latexmk, XeLaTeX'], ['latexmkLua', 'latexmk, LuaLaTeX'], ['directPdf', 'pdfLaTeX direct (sans Perl)'], ['directXe', 'XeLaTeX direct'], ['directLua', 'LuaLaTeX direct'], ['tectonic', 'Tectonic, XeTeX']) },
  { key: 'compile.autoMode', cat: 'compile', label: 'Compilation automatique', desc: '« Après une pause de frappe » enregistre le fichier avant de compiler.', control: sel(['onSave', "À l'enregistrement"], ['idle', 'Après une pause de frappe, enregistre automatiquement'], ['off', 'Désactivée']) },
  { key: 'compile.debounceMs', cat: 'compile', label: 'Délai après la frappe', desc: 'Plage 400 à 3000 ms. Ignoré si la compilation se fait à l\'enregistrement.', control: num(400, 3000, 'ms', 50) },
  { key: 'compile.externalQuietMs', cat: 'compile', label: 'Période de calme après une écriture externe', desc: 'Regroupe les écritures successives d\'un agent en une seule compilation.', control: num(300, 5000, 'ms', 100) },
  { key: 'compile.outDir', cat: 'compile', label: 'Dossier de build', desc: 'Fichiers auxiliaires et PDF, relatif au document racine.', control: { kind: 'text', mono: true } },
  { key: 'compile.copyPdfToRootDir', cat: 'compile', label: 'Copier le PDF à côté du document racine', control: bool },
  { key: 'compile.revealProblems', cat: 'compile', label: 'Ouvrir les problèmes en cas d\'erreur', desc: 'Affiche l\'onglet Problèmes du panneau bas après un échec.', control: sel(['always', 'Toujours'], ['ifClosed', 'Si le panneau est fermé'], ['never', 'Jamais']) },
  { key: 'compile.shellEscape', cat: 'compile', label: 'Autoriser shell-escape', desc: 'Nécessaire pour minted et l\'externalisation TikZ. Désactivé dans les dossiers non approuvés.', control: bool },
  { key: 'compile.saveAllBeforeBuild', cat: 'compile', label: 'Enregistrer tous les fichiers avant de compiler', control: bool },
  { key: 'compile.stallTimeoutMs', cat: 'compile', label: 'Délai de blocage', desc: 'Compilation arrêtée sans sortie pendant ce délai (suspendu pendant une installation MiKTeX).', control: num(10000, 300000, 'ms', 1000) },
  { key: 'compile.compileOnOpen', cat: 'compile', label: "Compiler à l'ouverture", desc: 'Si aucun PDF à jour n\'existe.', control: bool },
  { key: 'compile.extraArgs', cat: 'compile', label: 'Arguments supplémentaires', desc: 'Ajoutés à la commande de l\'outil principal (tableau JSON).', control: { kind: 'json' } },
  { key: 'tex.distribution', cat: 'compile', label: 'Distribution TeX', control: sel(['auto', 'Automatique'], ['texlive', 'TeX Live'], ['miktex', 'MiKTeX'], ['tectonic', 'Tectonic']) },
  { key: 'tex.binDir', cat: 'compile', label: 'Dossier des binaires TeX', desc: 'Dossier contenant pdflatex.exe. Vide : détection automatique.', control: { kind: 'text', mono: true, nullable: true, placeholder: 'C:\\texlive\\2026\\bin\\windows' } },
  { key: 'tex.perlPath', cat: 'compile', label: 'Chemin de Perl', control: { kind: 'text', mono: true, nullable: true, placeholder: 'perl.exe' } },
  { key: 'tex.miktexEnableInstaller', cat: 'compile', label: 'Installation des paquets MiKTeX pendant la compilation', control: bool },
  { key: 'pdf.rulers', cat: 'pdf', label: 'Règles graduées', desc: 'Centimètres sur la page réelle, graduation tous les 5 mm.', control: bool },
  { key: 'pdf.followCursor', cat: 'pdf', label: 'Suivre le curseur', desc: 'SyncTeX avant silencieux à chaque déplacement du curseur.', control: bool },
  { key: 'pdf.inverseTrigger', cat: 'pdf', label: 'SyncTeX inverse', control: sel(['ctrlClick', 'Ctrl+clic'], ['doubleClick', 'Double-clic']) },
  { key: 'pdf.defaultFit', cat: 'pdf', label: 'Ajustement par défaut', control: sel(['textWidth', 'Largeur du texte'], ['pageWidth', 'Largeur de page'], ['page', 'Page entière']) },
  { key: 'pdf.scrollMode', cat: 'pdf', label: 'Défilement', control: sel(['continuous', 'Continu'], ['page', 'Page à page']) },
  { key: 'pdf.bitmapCachePages', cat: 'pdf', label: 'Pages gardées en mémoire', control: num(2, 60, 'pages') },
  { key: 'pdf.maxDevicePixelRatio', cat: 'pdf', label: 'Résolution maximale', desc: 'Plafond du devicePixelRatio du rendu.', control: num(1, 4, undefined, 0.5) },
  { key: 'synctex.backend', cat: 'pdf', label: 'Moteur SyncTeX', control: sel(['auto', 'Automatique (index natif, sinon binaire)'], ['native', 'Index natif'], ['cli', 'Binaire synctex']) },
  { key: 'synctex.markerMs', cat: 'pdf', label: 'Durée du repère SyncTeX', control: num(300, 5000, 'ms', 100) },
  { key: 'terminal.defaultProfile', cat: 'terminal', label: 'Profil par défaut', control: sel(['powershell', 'PowerShell'], ['cmd', 'cmd'], ['ollama', 'Ollama'], ['claude', 'Claude Code'], ['codex', 'Codex']) },
  { key: 'terminal.fontFamily', cat: 'terminal', label: 'Police', desc: 'Vide : police de l\'éditeur.', control: { kind: 'text', nullable: true } },
  { key: 'terminal.fontSize', cat: 'terminal', label: 'Taille de police', control: num(8, 32, 'px') },
  { key: 'terminal.scrollback', cat: 'terminal', label: 'Lignes conservées', control: num(500, 100000, 'lignes', 500) },
  { key: 'terminal.webgl', cat: 'terminal', label: 'Rendu WebGL', desc: 'Automatique : désactivé si le GPU est intégré et l\'économiseur actif.', control: sel(['auto', 'Automatique'], ['on', 'Activé'], ['off', 'Désactivé']) },
  { key: 'terminal.confirmMultilinePaste', cat: 'terminal', label: 'Confirmer le collage de plusieurs lignes', control: bool },
  { key: 'terminal.profiles', cat: 'terminal', label: 'Profils utilisateur', desc: 'Ajoutés ou remplaçant un profil intégré de même id (JSON).', control: { kind: 'json' } },
  { key: 'ai.enabled', cat: 'ai', label: "Activer l'IA locale", desc: 'Désactivée : aucune sonde réseau vers Ollama.', control: bool },
  { key: 'ai.ollamaHost', cat: 'ai', label: "Hôte d'Ollama", control: { kind: 'text', mono: true } },
  { key: 'ai.chatModel', cat: 'ai', label: 'Modèle de chat', desc: 'Vide : premier modèle de rôle chat.', control: { kind: 'text', mono: true, nullable: true } },
  { key: 'ai.numCtx', cat: 'ai', label: 'Taille du contexte (num_ctx)', control: num(2048, 262144, 'jetons', 1024) },
  { key: 'ai.temperature', cat: 'ai', label: 'Température', control: num(0, 2, undefined, 0.05) },
  { key: 'ai.keepAlive', cat: 'ai', label: 'Maintien en mémoire (keep_alive)', control: { kind: 'text', mono: true } },
  { key: 'ai.errorContextLines', cat: 'ai', label: 'Lignes autour des erreurs', control: num(0, 50, 'lignes') },
  { key: 'ai.fim.enabled', cat: 'ai', label: 'Ghost text FIM (v1)', desc: 'Réservé à la v1.', control: bool },
  { key: 'layout.assistantMode', cat: 'appearance', label: 'Placement de l\'assistant', desc: 'Automatique : colonne à partir de 1400 px, onglet en dessous.', control: sel(['auto', 'Automatique'], ['column', 'Colonne'], ['tab', 'Onglet du dock'], ['hidden', 'Masqué']) },
  { key: 'keyboard.profile', cat: 'keys', label: 'Profil de raccourcis', control: sel(['texstudio', 'TeXstudio'], ['vscode', 'VS Code / Overleaf']) },
  { key: 'keyboard.layout', cat: 'keys', label: 'Disposition du clavier', desc: 'Pour les libellés affichés ; les raccourcis suivent la position physique des touches.', control: sel(['auto', 'Automatique'], ['azertyFr', 'AZERTY français'], ['qwertyUs', 'QWERTY US']) },
  { key: 'keyboard.keepTexstudioFormatting', cat: 'keys', label: 'Garder les raccourcis de mise en forme TeXstudio', desc: 'Profil VS Code : Ctrl+B reste \\textbf ; sinon préfixe Ctrl+L façon LaTeX Workshop.', control: bool },
  { key: 'performance.preset', cat: 'advanced', label: 'Préréglage de performance', desc: 'Change les réglages marqués B/P qui n\'ont pas été définis explicitement.', control: sel(['portable', 'Portable'], ['desktop', 'Bureau']) },
  { key: 'project.rootFollowsActive', cat: 'advanced', label: 'La racine suit le fichier actif', control: bool },
  { key: 'files.exclude', cat: 'advanced', label: 'Fichiers masqués dans l\'arbre', control: { kind: 'json' } },
  { key: 'dev.showMetrics', cat: 'advanced', label: 'Afficher les mesures (développeur)', control: bool },
];

const PROJECT_ALLOWED = new Set<string>([
  'tex.distribution', 'editor.tabSize', 'editor.insertSpaces', 'editor.newFileEol', 'editor.newFileEncoding',
  'editor.trimTrailingWhitespace', 'synctex.backend', 'pdf.followCursor', 'ai.chatModel', 'ai.numCtx', 'files.exclude',
]);
export const projectAllowed = (k: string) => k.startsWith('compile.') || PROJECT_ALLOWED.has(k);
