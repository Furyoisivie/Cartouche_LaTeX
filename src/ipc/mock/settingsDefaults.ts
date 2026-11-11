// SPDX-License-Identifier: GPL-3.0-or-later
// Défauts et bornes des réglages (cahier des charges 3.6), utilisés par le backend simulé.
// Le cœur Rust (settings/schema.rs) est la référence en production.
import type { Settings } from '../types';

export const DEFAULT_SETTINGS: Settings = {
  'appearance.theme': 'system',
  'appearance.density': 'compact',
  'appearance.uiScale': null,
  'appearance.reduceMotion': 'system',
  'window.nativeTitleBar': false,
  'editor.fontFamily': 'IBM Plex Mono',
  'editor.fontSize': 13,
  'editor.lineHeight': 1.54,
  'editor.tabSize': 2,
  'editor.insertSpaces': true,
  'editor.wordWrap': true,
  'editor.ligatures': false,
  'editor.autoSave': 'off',
  'editor.autoSaveDelayMs': 1000,
  'editor.newFileEol': 'lf',
  'editor.newFileEncoding': 'utf-8',
  'editor.trimTrailingWhitespace': false,
  'compile.recipe': 'latexmkPdf',
  'compile.autoMode': 'onSave',
  'compile.debounceMs': 900,
  'compile.externalQuietMs': 1000,
  'compile.outDir': '.build',
  'compile.copyPdfToRootDir': true,
  'compile.revealProblems': 'ifClosed',
  'compile.shellEscape': false,
  'compile.saveAllBeforeBuild': true,
  'compile.stallTimeoutMs': 30000,
  'compile.compileOnOpen': false,
  'compile.extraArgs': [],
  'tex.distribution': 'auto',
  'tex.binDir': null,
  'tex.perlPath': null,
  'tex.miktexEnableInstaller': false,
  'pdf.rulers': true,
  'pdf.followCursor': false,
  'pdf.inverseTrigger': 'ctrlClick',
  'pdf.defaultFit': 'textWidth',
  'pdf.scrollMode': 'continuous',
  'pdf.bitmapCachePages': 6,
  'pdf.maxDevicePixelRatio': 1.5,
  'synctex.backend': 'auto',
  'synctex.markerMs': 1200,
  'terminal.defaultProfile': 'powershell',
  'terminal.fontFamily': null,
  'terminal.fontSize': 13,
  'terminal.scrollback': 5000,
  'terminal.webgl': 'auto',
  'terminal.confirmMultilinePaste': true,
  'terminal.profiles': [],
  'ai.enabled': true,
  'ai.ollamaHost': 'http://127.0.0.1:11434',
  'ai.chatModel': null,
  'ai.numCtx': 16384,
  'ai.temperature': 0.3,
  'ai.keepAlive': '10m',
  'ai.errorContextLines': 10,
  'ai.fim.enabled': false,
  'ai.fim.model': null,
  'ai.providers': [],
  'layout.preset': 'writing',
  'layout.assistantMode': 'auto',
  'keyboard.profile': 'texstudio',
  'keyboard.layout': 'auto',
  'keyboard.keepTexstudioFormatting': true,
  'performance.preset': 'portable',
  'project.rootFollowsActive': false,
  'files.exclude': [
    '.build/**', '**/*.aux', '**/*.log', '**/*.fls', '**/*.fdb_latexmk', '**/*.synctex.gz', '**/*.out', '**/*.toc',
    '**/*.bbl', '**/*.blg', '**/*.bcf', '**/*.run.xml', '.git/**', '.cartouche/**',
  ],
  'onboarding.completed': false,
  'dev.showMetrics': false,
};

const BOUNDS: Record<string, [number, number]> = {
  'appearance.uiScale': [0.9, 2],
  'editor.fontSize': [8, 32],
  'editor.lineHeight': [1, 2.5],
  'editor.tabSize': [1, 8],
  'editor.autoSaveDelayMs': [200, 10000],
  'compile.debounceMs': [400, 3000],
  'compile.externalQuietMs': [300, 5000],
  'compile.stallTimeoutMs': [10000, 300000],
  'pdf.bitmapCachePages': [2, 60],
  'pdf.maxDevicePixelRatio': [1, 4],
  'synctex.markerMs': [300, 5000],
  'terminal.fontSize': [8, 32],
  'terminal.scrollback': [500, 100000],
  'ai.numCtx': [2048, 262144],
  'ai.temperature': [0, 2],
  'ai.errorContextLines': [0, 50],
};

export function validateSetting(key: string, value: unknown): string | null {
  if (!(key in DEFAULT_SETTINGS)) return `Réglage inconnu : ${key}`;
  const def = (DEFAULT_SETTINGS as unknown as Record<string, unknown>)[key];
  const b = BOUNDS[key];
  if (b) {
    if (typeof value !== 'number' || Number.isNaN(value)) return `${key} doit être un nombre.`;
    if (value < b[0] || value > b[1]) return `${key} doit être compris entre ${b[0]} et ${b[1]}.`;
  } else if (def !== null && typeof def !== typeof value) {
    return `${key} : type inattendu.`;
  }
  return null;
}

const PROJECT_ALLOWED = [
  'tex.distribution', 'editor.tabSize', 'editor.insertSpaces', 'editor.newFileEol', 'editor.newFileEncoding',
  'editor.trimTrailingWhitespace', 'synctex.backend', 'pdf.followCursor', 'ai.chatModel', 'ai.numCtx', 'files.exclude',
];
export const PROJECT_KEYS = (k: string) => k.startsWith('compile.') || PROJECT_ALLOWED.includes(k);
