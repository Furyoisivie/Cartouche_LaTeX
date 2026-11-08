// SPDX-License-Identifier: GPL-3.0-or-later
// Contrôle d'exécution `freezePrototype` (I-5 de la revue). Chaque chunk JavaScript du build est
// importé dans un vrai navigateur (Chromium sans interface, via playwright-core), deux fois : une fois
// normalement et une fois après `Object.freeze(Object.prototype)` comme le fait Tauri. Échec si l'import
// gelé lève une erreur que l'import normal ne lève pas : c'est la classe de bogue de l'intégration
// (terminal jamais chargé), quelle que soit la forme de l'affectation fautive. Les chunks paresseux
// (xterm.js et son addon WebGL, PDF.js, markdown-it, Réglages, onboarding) sont tous couverts.
//
// Usage : node scripts/check-frozen.mjs [dossier]   (défaut : dist ; CHROME=/chemin/chrome)
// Sans navigateur trouvé : avertissement et code 0, sauf si CHECK_FROZEN_REQUIRED=1 (CI).
import { createServer } from 'node:http';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { extname, join, resolve, normalize } from 'node:path';
import { findBrowser } from './browser.mjs';

const dir = resolve(process.argv[2] ?? 'dist');
const exe = findBrowser();
if (!exe) {
  const msg = 'check-frozen : aucun Chrome, Chromium ou Edge trouvé (variable CHROME) ; contrôle non exécuté.';
  if (process.env.CHECK_FROZEN_REQUIRED === '1') {
    console.error(`ÉCHEC : ${msg}`);
    process.exit(1);
  }
  console.warn(msg);
  process.exit(0);
}
const { chromium } = await import('playwright-core');

const TYPES = { '.js': 'text/javascript', '.css': 'text/css', '.html': 'text/html', '.json': 'application/json', '.woff2': 'font/woff2', '.woff': 'font/woff', '.mjs': 'text/javascript', '.wasm': 'application/wasm' };
const server = createServer((req, res) => {
  const url = new URL(req.url ?? '/', 'http://x');
  if (url.pathname === '/__probe.html') {
    const frozen = url.searchParams.get('frozen') === '1';
    res.writeHead(200, { 'content-type': 'text/html' });
    res.end(`<!doctype html><meta charset="utf-8"><div id="root"></div><script>${frozen ? 'Object.freeze(Object.prototype);' : ''}</script>`);
    return;
  }
  const p = normalize(join(dir, decodeURIComponent(url.pathname)));
  if (!p.startsWith(dir) || !existsSync(p)) {
    res.writeHead(404).end();
    return;
  }
  res.writeHead(200, { 'content-type': TYPES[extname(p)] ?? 'application/octet-stream' });
  res.end(readFileSync(p));
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const base = `http://127.0.0.1:${server.address().port}`;
const browser = await chromium.launch({ executablePath: exe, args: ['--no-sandbox', '--disable-gpu'] });

async function importIn(frozen, file) {
  const page = await browser.newPage();
  try {
    await page.goto(`${base}/__probe.html?frozen=${frozen ? 1 : 0}`);
    return await page.evaluate(async (u) => {
      try {
        await Promise.race([import(u), new Promise((r) => setTimeout(r, 8000))]);
        return null;
      } catch (e) {
        return `${e && e.constructor ? e.constructor.name : typeof e}: ${String(e && e.message).slice(0, 240)}`;
      }
    }, `${base}/assets/${file}`);
  } finally {
    await page.close();
  }
}

const files = readdirSync(join(dir, 'assets')).filter((f) => f.endsWith('.js')).sort();
const failures = [];
let next = 0;
async function lane() {
  while (next < files.length) {
    const f = files[next++];
    const [normal, frozen] = await Promise.all([importIn(false, f), importIn(true, f)]);
    if (frozen && frozen !== normal) failures.push(`${f} : ${frozen}`);
    if (process.env.CHECK_FROZEN_VERBOSE) console.log(f, normal, frozen);
  }
}
try {
  await Promise.all(Array.from({ length: 4 }, lane));
} finally {
  await browser.close();
  server.close();
}
console.log(`freezePrototype : ${files.length} chunks importés sous Object.prototype gelé (Chromium), ${failures.length} échec(s).`);
for (const x of failures) console.error(`ÉCHEC : ${x}`);
process.exit(failures.length ? 1 : 0);
