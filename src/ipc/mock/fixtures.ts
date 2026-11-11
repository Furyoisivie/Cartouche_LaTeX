// SPDX-License-Identifier: GPL-3.0-or-later
// Données du backend simulé : projet de démonstration (sources réelles compilées par
// scripts/gen-mock-fixtures.mjs), PDF de démonstration, table SyncTeX, journal.
import type * as T from '../types';
import rapport from './project/rapport.tex?raw';
import ikerSty from './project/iker.sty?raw';
import intro from './project/sections/introduction.tex?raw';
import archi from './project/sections/architecture.tex?raw';
import dimens from './project/sections/dimensionnement.tex?raw';
import commande from './project/sections/commande.tex?raw';
import bib from './project/references.bib?raw';
import demoLog from './demo.log.txt?raw';
import synctexTable from './synctex.json';
import demoPdfUrl from './assets/demo.pdf?url';

export const PROJECT_DIR = 'C:\\Users\\iker\\Documents\\axe-lineaire';
export const PROJECT_NAME = 'axe-lineaire';
export { demoLog, demoPdfUrl };
export const SYNCTEX = synctexTable as Record<string, Record<string, T.PdfRect[]>>;

export const INITIAL_FILES: Record<string, string> = {
  'rapport.tex': rapport,
  'iker.sty': ikerSty,
  'references.bib': bib,
  'sections/introduction.tex': intro,
  'sections/architecture.tex': archi,
  'sections/dimensionnement.tex': dimens,
  'sections/commande.tex': commande,
};
export const BINARY_FILES: { rel: string; sizeBytes: number; role: T.FileRole }[] = [
  { rel: 'figures/axe-vue-ensemble.png', sizeBytes: 182_311, role: 'image' },
  { rel: 'figures/courbe-couple.pdf', sizeBytes: 44_120, role: 'pdf' },
  { rel: '.build/rapport.pdf', sizeBytes: 188_067, role: 'pdf' },
  { rel: '.build/rapport.aux', sizeBytes: 4_210, role: 'aux' },
  { rel: '.build/rapport.log', sizeBytes: 40_138, role: 'aux' },
  { rel: '.latexmkrc', sizeBytes: 64, role: 'other' },
];

export function roleOf(rel: string): T.FileRole {
  const ext = rel.split('.').pop()?.toLowerCase() ?? '';
  if (ext === 'tex') return 'tex';
  if (ext === 'bib') return 'bib';
  if (ext === 'sty') return 'sty';
  if (ext === 'cls') return 'cls';
  if (['png', 'jpg', 'jpeg', 'svg', 'eps'].includes(ext)) return 'image';
  if (ext === 'pdf') return 'pdf';
  if (['aux', 'log', 'toc', 'out', 'fls', 'bbl', 'blg'].includes(ext)) return 'aux';
  return 'other';
}

export const RECIPES: T.Recipe[] = [
  { id: 'latexmkPdf', label: 'latexmk, pdfLaTeX', engine: 'pdflatex', available: true, unavailableReason: null,
    commandPreview: 'latexmk -pdf -synctex=1 -interaction=nonstopmode -file-line-error -outdir=.build rapport.tex' },
  { id: 'latexmkXe', label: 'latexmk, XeLaTeX', engine: 'xelatex', available: true, unavailableReason: null,
    commandPreview: 'latexmk -xelatex -synctex=1 -interaction=nonstopmode -file-line-error -outdir=.build rapport.tex' },
  { id: 'latexmkLua', label: 'latexmk, LuaLaTeX', engine: 'lualatex', available: true, unavailableReason: null,
    commandPreview: 'latexmk -lualatex -synctex=1 -interaction=nonstopmode -file-line-error -outdir=.build rapport.tex' },
  { id: 'directPdf', label: 'pdfLaTeX direct', engine: 'pdflatex', available: true, unavailableReason: null,
    commandPreview: 'pdflatex -synctex=1 -interaction=nonstopmode -file-line-error -output-directory=.build rapport.tex' },
  { id: 'directXe', label: 'XeLaTeX direct', engine: 'xelatex', available: true, unavailableReason: null,
    commandPreview: 'xelatex -synctex=1 -interaction=nonstopmode -file-line-error -output-directory=.build rapport.tex' },
  { id: 'directLua', label: 'LuaLaTeX direct', engine: 'lualatex', available: true, unavailableReason: null,
    commandPreview: 'lualatex -synctex=1 -interaction=nonstopmode -file-line-error -output-directory=.build rapport.tex' },
  { id: 'tectonic', label: 'Tectonic, XeTeX', engine: 'xetexTectonic', available: false,
    unavailableReason: 'Tectonic absent : téléchargement possible depuis Réglages > Compilation.',
    commandPreview: 'tectonic -X compile --synctex --keep-logs --keep-intermediates --outdir .build rapport.tex' },
];

export const MODELS: T.ModelInfo[] = [
  { name: 'qwen3.5:9b', digest: 'a1b2c3', sizeBytes: 5_800_000_000, family: 'qwen3', parameterSize: '9.2B',
    quantization: 'Q4_K_M', capabilities: ['completion', 'tools', 'thinking'], roles: ['chat'], contextLength: 262144,
    loaded: true, modifiedAtMs: Date.now() - 86_400_000 * 3 },
  { name: 'qwen3.5:4b', digest: 'd4e5f6', sizeBytes: 2_800_000_000, family: 'qwen3', parameterSize: '4.0B',
    quantization: 'Q4_K_M', capabilities: ['completion', 'tools'], roles: ['chat'], contextLength: 262144,
    loaded: false, modifiedAtMs: Date.now() - 86_400_000 * 10 },
  { name: 'qwen2.5-coder:1.5b-base', digest: '0718aa', sizeBytes: 986_000_000, family: 'qwen2', parameterSize: '1.5B',
    quantization: 'Q4_K_M', capabilities: ['completion', 'insert'], roles: ['fim'], contextLength: 32768,
    loaded: false, modifiedAtMs: Date.now() - 86_400_000 * 20 },
  { name: 'qwen3-embedding:0.6b', digest: '99ffee', sizeBytes: 639_000_000, family: 'qwen3', parameterSize: '0.6B',
    quantization: 'Q8_0', capabilities: ['embedding'], roles: ['embedding'], contextLength: 32768, loaded: false,
    modifiedAtMs: Date.now() - 86_400_000 * 30 },
];

// ---------------------------------------------------------------- fournisseurs d'IA (Palier 1b)
/** Identifiant fixe du fournisseur Ollama intégré (chemin local). */
export const OLLAMA_PROVIDER_ID = 'ollama';

export interface ProviderConfig {
  id: string; kind: T.ProviderKind; label: string; baseUrl: string; enabled: boolean; defaultModel: string | null;
}

/** Liste initiale : Ollama local + un exemple distant sans clé (illustre l'état « sans clé »). */
export const INITIAL_PROVIDERS: ProviderConfig[] = [
  { id: OLLAMA_PROVIDER_ID, kind: 'ollama', label: 'Ollama (local)', baseUrl: 'http://127.0.0.1:11434', enabled: true, defaultModel: null },
  { id: 'openai-compat-demo', kind: 'openaiCompat', label: 'Passerelle compatible OpenAI', baseUrl: 'https://api.exemple.test/v1', enabled: true, defaultModel: 'gpt-4o-mini' },
];

/** Petites listes de modèles simulées par type de fournisseur distant. */
export function remoteModelsFor(kind: T.ProviderKind): T.ModelInfo[] {
  const base = (name: string, param: string, ctx: number): T.ModelInfo => ({
    name, digest: name.slice(0, 6), sizeBytes: 0, family: kind, parameterSize: param, quantization: null,
    capabilities: ['completion', 'tools'], roles: ['chat'], contextLength: ctx, loaded: false, modifiedAtMs: Date.now(),
  });
  if (kind === 'anthropic') {
    return [
      base('claude-sonnet-4-5', '—', 200000),
      base('claude-opus-4-1', '—', 200000),
      base('claude-haiku-4-5', '—', 200000),
    ];
  }
  // openaiCompat
  return [
    base('gpt-4o-mini', '—', 128000),
    base('gpt-4o', '—', 128000),
    base('o4-mini', '—', 200000),
  ];
}

/** Réponse simulée de l'assistant : un paragraphe, un bloc latex, un paragraphe. */
export const CHAT_REPLY = `Voici le tableau avec une quatrième colonne de type \`S\`. Les valeurs à 1000 tr/min sont des estimations tirées de courbes typiques : vérifiez-les sur les fiches techniques.

\`\`\`latex
\\begin{tabular}{l S[table-format=1.2] S S[table-format=1.2]}
  \\toprule
  Référence & {Couple (\\unit{N.m})} & {Masse (\\unit{g})} & {À \\qty{1000}{tr/min}} \\\\
  \\midrule
  17HS4401 & 0.40 & 280 & 0.22 \\\\
  17HS8401 & 0.52 & 350 & 0.31 \\\\
  \\bottomrule
\\end{tabular}
\`\`\`

Les unités passent dans l'en-tête, ce qui devrait aussi supprimer la bad box signalée sur ce tableau. Aucun paquet supplémentaire n'est nécessaire : \`siunitx\` et \`booktabs\` sont déjà chargés.`;

export const FIX_REPLY = {
  explanation:
    "La commande \\undefinedcommand n'est définie par aucun paquet chargé. Elle est supprimée ; si elle devait produire du texte, définissez-la avec \\newcommand dans iker.sty.",
  edits: [] as { file: string; startLine: number; endLine: number; replacement: string }[],
  packagesRequired: [] as string[],
};

export const TERMINAL_BANNER: Record<string, string> = {
  powershell: 'PowerShell 7.5.4\r\n\r\n',
  cmd: 'Microsoft Windows [version 10.0.26100.4652]\r\n(c) Microsoft Corporation. Tous droits réservés.\r\n\r\n',
  ollama:
    'NAME          ID              SIZE      PROCESSOR    CONTEXT    UNTIL\r\nqwen3.5:9b    a1b2c3d4e5f6    7.1 GB    100% GPU     16384      9 minutes from now\r\n\r\n',
  claude:
    '\x1b[38;2;215;119;87m✻\x1b[0m \x1b[1mClaude Code\x1b[0m  \x1b[2m' + 'C:\\Users\\iker\\Documents\\axe-lineaire' + '\x1b[0m\r\n\r\n' +
    '\x1b[2m(terminal simulé : le texte saisi est renvoyé en écho)\x1b[0m\r\n\r\n',
  codex: '',
};
