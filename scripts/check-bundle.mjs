// SPDX-License-Identifier: GPL-3.0-or-later
// Budget de taille (PERF-08) et vérification du montage paresseux (UI-11) :
// - JavaScript initial (chunk d'entrée + imports statiques, gzip) <= 250 Ko ;
// - pdfjs-dist, @xterm/*, markdown-it, Réglages et onboarding absents du graphe initial.
// Usage : node scripts/check-bundle.mjs [dossier]   (défaut : dist)
import { readFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { gzipSync } from 'node:zlib';
import { readdirSync } from 'node:fs';
import { countProtoAssignments } from './freeze-prototype-compat.mjs';

const dir = process.argv[2] ?? 'dist';
const manifestPath = join(dir, '.vite', 'manifest.json');
if (!existsSync(manifestPath)) {
  console.error(`Manifeste introuvable (${manifestPath}) : activer build.manifest dans vite.config.ts.`);
  process.exit(1);
}
const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
const entry = Object.entries(manifest).find(([, v]) => v.isEntry);
if (!entry) throw new Error("Pas de chunk d'entrée");

const seen = new Set();
const order = [];
const visit = (key) => {
  if (seen.has(key)) return;
  seen.add(key);
  const c = manifest[key];
  order.push(key);
  for (const i of c.imports ?? []) visit(i);
};
visit(entry[0]);

let gz = 0;
let raw = 0;
const files = [];
for (const k of order) {
  const f = manifest[k].file;
  if (!f.endsWith('.js')) continue;
  const buf = readFileSync(join(dir, f));
  const g = gzipSync(buf, { level: 9 }).length;
  gz += g;
  raw += buf.length;
  files.push({ k, f, g });
}
const BUDGET = 250 * 1024;
console.log(`JavaScript initial : ${(raw / 1024).toFixed(1)} Ko, ${(gz / 1024).toFixed(1)} Ko gzip (budget ${BUDGET / 1024} Ko)`);
for (const x of files.sort((a, b) => b.g - a.g).slice(0, 8)) console.log(`  ${(x.g / 1024).toFixed(1).padStart(6)} Ko  ${x.k}`);

const FORBIDDEN = [/pdfjs-dist/, /@xterm\//, /markdown-it/, /src\/settings\//, /src\/onboarding\//];
const offenders = [];
for (const k of order) {
  const src = manifest[k].src ?? k;
  if (FORBIDDEN.some((re) => re.test(src) || re.test(k))) offenders.push(src);
  // Les modules agrégés dans un chunk ne sont pas listés : on vérifie aussi le contenu.
}
const initialCode = files.map((x) => readFileSync(join(dir, x.f), 'utf8')).join('\n');
const MARKERS = [
  ['pdfjs-dist', /GlobalWorkerOptions|PDFDocumentLoadingTask/],
  ['@xterm/xterm', /_coreService|onRenderedViewportChange/],
  ['markdown-it', /normalizeLinkText|validateLink/],
];
for (const [name, re] of MARKERS) if (re.test(initialCode)) offenders.push(`${name} (contenu détecté)`);

let failed = false;
// freezePrototype (tauri.conf.json) : contrôle d'exécution réel dans scripts/check-frozen.mjs
// (chaque chunk importé sous Object.prototype gelé) ; ici, diagnostic statique rapide en complément.
const protoHits = [];
for (const f of readdirSync(join(dir, 'assets'))) {
  if (!f.endsWith('.js')) continue;
  const n = countProtoAssignments(readFileSync(join(dir, 'assets', f), 'utf8'));
  if (n) protoHits.push(`${f} (${n})`);
}
if (protoHits.length) {
  console.error(`ÉCHEC : affectations incompatibles avec freezePrototype : ${protoHits.join(', ')}`);
  failed = true;
}
if (gz > BUDGET) {
  console.error(`ÉCHEC : JavaScript initial au-delà du budget (${(gz / 1024).toFixed(1)} Ko > 250 Ko).`);
  failed = true;
}
if (offenders.length) {
  console.error(`ÉCHEC : modules paresseux présents au démarrage : ${[...new Set(offenders)].join(', ')}`);
  failed = true;
}
if (!failed) console.log('Montage paresseux vérifié : PDF.js, xterm.js, markdown-it, Réglages et onboarding hors du graphe initial.');
process.exit(failed ? 1 : 0);
