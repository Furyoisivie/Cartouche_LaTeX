// SPDX-License-Identifier: GPL-3.0-or-later
// Recherche d'un navigateur Chromium pour les scripts de contrôle (Linux, Windows, macOS).
import { existsSync } from 'node:fs';
import { join } from 'node:path';

export function findBrowser() {
  if (process.env.CHROME) return existsSync(process.env.CHROME) ? process.env.CHROME : null;
  const pf = [process.env.PROGRAMFILES, process.env['PROGRAMFILES(X86)'], process.env.LOCALAPPDATA].filter(Boolean);
  const candidates =
    process.platform === 'win32'
      ? pf.flatMap((d) => [
          join(d, 'Google', 'Chrome', 'Application', 'chrome.exe'),
          join(d, 'Microsoft', 'Edge', 'Application', 'msedge.exe'),
        ])
      : process.platform === 'darwin'
        ? ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Chromium.app/Contents/MacOS/Chromium']
        : ['/usr/bin/google-chrome', '/usr/bin/google-chrome-stable', '/usr/bin/chromium', '/usr/bin/chromium-browser', '/snap/bin/chromium', '/usr/bin/microsoft-edge'];
  return candidates.find((c) => existsSync(c)) ?? null;
}
