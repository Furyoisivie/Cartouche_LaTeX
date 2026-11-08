// SPDX-License-Identifier: GPL-3.0-or-later
// Génère THIRD_PARTY_NOTICES.md (B-3 de la revue, spec 4.4) à partir des métadonnées réelles :
// - Rust : `cargo metadata` pour la cible distribuée (Windows x86_64), dépendances normales de
//   l'application (ni dev, ni build), crates de l'espace de travail exclues ;
// - npm : dépendances de production de package-lock.json (champ `dev` absent) ;
// - polices IBM Plex (OFL-1.1) : avis de copyright et licence complète en tête.
// Les textes de licence sont lus dans les sources des paquets (LICENSE*, COPYING*, NOTICE*...) et
// regroupés quand ils sont identiques. Copie aussi LICENSE, la licence OFL et les avis dans
// src-tauri/resources/licenses/, embarqués par l'installeur (tauri.conf.json, bundle.resources).
//
// Usage : node scripts/gen-notices.mjs [--check]
//   --check : n'écrit rien, échoue si un fichier généré n'est pas à jour (CI).
//   CARTOUCHE_NOTICES_TARGET=<triple> : autre cible Rust (défaut x86_64-pc-windows-msvc).
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const CHECK = process.argv.includes('--check');
const TARGET = process.env.CARTOUCHE_NOTICES_TARGET ?? 'x86_64-pc-windows-msvc';
const APP_CRATE = 'cartouche';
const LIC_RE = /^(licen[cs]e|copying|notice|copyright|unlicense|authors?)([-._].*)?$/i;
const FONT_PKGS = ['@fontsource/ibm-plex-mono', '@fontsource/ibm-plex-sans', '@fontsource/ibm-plex-sans-condensed'];

const norm = (t) => t.replace(/\r\n?/g, '\n').replace(/[ \t]+$/gm, '').trim();

function licenseFiles(dir, declared) {
  const out = [];
  const seen = new Set();
  const add = (p) => {
    if (!p || seen.has(p) || !existsSync(p) || !statSync(p).isFile()) return;
    seen.add(p);
    const text = norm(readFileSync(p, 'utf8'));
    if (text) out.push({ name: relative(dir, p).replace(/\\/g, '/'), text });
  };
  if (declared) add(resolve(dir, declared));
  if (existsSync(dir)) for (const f of readdirSync(dir).sort()) if (LIC_RE.test(f)) add(join(dir, f));
  return out;
}

// ---------------------------------------------------------------- Rust
function rustPackages() {
  const raw = execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', TARGET], {
    cwd: ROOT,
    maxBuffer: 256 << 20,
    encoding: 'utf8',
  });
  const m = JSON.parse(raw);
  const byId = new Map(m.packages.map((p) => [p.id, p]));
  const nodes = new Map(m.resolve.nodes.map((n) => [n.id, n]));
  const members = new Set(m.workspace_members);
  const app = m.packages.find((p) => p.name === APP_CRATE && members.has(p.id));
  if (!app) throw new Error(`crate ${APP_CRATE} introuvable`);
  const keep = new Set();
  const stack = [app.id];
  while (stack.length) {
    const id = stack.pop();
    for (const d of nodes.get(id)?.deps ?? []) {
      // Dépendances normales seulement (kind null) : ce qui est lié dans l'exécutable.
      if (!d.dep_kinds.some((k) => k.kind === null)) continue;
      if (keep.has(d.pkg)) continue;
      keep.add(d.pkg);
      stack.push(d.pkg);
    }
  }
  const pkgs = [...keep]
    .filter((id) => !members.has(id))
    .map((id) => byId.get(id))
    .map((p) => ({
      eco: 'crate',
      name: p.name,
      version: p.version,
      license: p.license ?? (p.license_file ? `voir ${p.license_file}` : 'non déclarée'),
      url: p.repository ?? p.homepage ?? `https://crates.io/crates/${p.name}`,
      files: licenseFiles(dirname(p.manifest_path), p.license_file),
      authors: p.authors ?? [],
    }));
  // Crate publiée sans fichier de licence : texte du même dépôt livré par une crate sœur
  // (ex. alloc-stdlib et alloc-no-stdlib, selectors et servo_arc), parmi tous les paquets connus.
  for (const p of pkgs.filter((x) => !x.files.length)) {
    const sib = m.packages
      .filter((q) => q.repository && q.repository === p.url && q.name !== p.name && q.license === p.license)
      .map((q) => ({ q, files: licenseFiles(dirname(q.manifest_path), q.license_file) }))
      .find((x) => x.files.length);
    if (sib) p.files = sib.files.map((f) => ({ ...f, name: `${f.name} du dépôt, via ${sib.q.name} ${sib.q.version}` }));
  }
  return pkgs;
}

// ---------------------------------------------------------------- npm
function npmPackages() {
  const lock = JSON.parse(readFileSync(join(ROOT, 'package-lock.json'), 'utf8'));
  const out = [];
  for (const [path, e] of Object.entries(lock.packages ?? {})) {
    // Dépendances optionnelles : binaires natifs de Node (ex. @napi-rs/canvas, que pdf.js n'utilise que
    // sous Node), jamais inclus dans le bundle du webview.
    if (!path || e.dev || e.devOptional || e.optional || e.link) continue;
    const dir = join(ROOT, path);
    const name = e.name ?? path.replace(/^.*node_modules\//, '');
    let license = e.license;
    let url;
    const pj = join(dir, 'package.json');
    if (existsSync(pj)) {
      const j = JSON.parse(readFileSync(pj, 'utf8'));
      license ??= typeof j.license === 'string' ? j.license : j.license?.type;
      url = typeof j.repository === 'string' ? j.repository : j.repository?.url;
      url ??= j.homepage;
    }
    if (!existsSync(dir) && e.optional) continue; // binaire d'une autre plateforme, non installé
    out.push({
      eco: 'npm',
      name,
      version: e.version,
      license: license ?? 'non déclarée',
      url: (url ?? `https://www.npmjs.com/package/${name}`).replace(/^git\+/, '').replace(/\.git$/, ''),
      files: licenseFiles(dir),
    });
  }
  return out;
}

// ---------------------------------------------------------------- Rendu
function render(rust, npm) {
  const all = [...rust, ...npm].sort((a, b) => a.eco.localeCompare(b.eco) || a.name.localeCompare(b.name) || a.version.localeCompare(b.version));
  const texts = new Map(); // empreinte -> { text, users[] }
  const missing = [];
  for (const p of all) {
    if (!p.files.length) {
      missing.push(p);
      const ref = referenceText(p.license, p.authors ?? [], all.flatMap((x) => x.files.map((f) => f.text)));
      if (ref) p.files = [{ name: `texte de référence ${p.license}`, text: ref }];
    }
    for (const f of p.files) {
      const h = createHash('sha256').update(f.text).digest('hex').slice(0, 12);
      if (!texts.has(h)) texts.set(h, { text: f.text, users: [] });
      texts.get(h).users.push(`${p.name} ${p.version} (${f.name})`);
      f.hash = h;
    }
  }
  const byLicense = new Map();
  for (const p of all) byLicense.set(p.license, (byLicense.get(p.license) ?? 0) + 1);

  const L = [];
  L.push('# Avis de tiers');
  L.push('');
  L.push('Cartouche est distribué sous licence GPL-3.0-or-later (fichier `LICENSE`). Il incorpore les composants tiers ci-dessous, chacun sous sa propre licence, dont les textes sont reproduits dans ce document.');
  L.push('');
  L.push('Fichier généré par `node scripts/gen-notices.mjs` à partir de `cargo metadata` (cible ' + '`' + TARGET + '`' + ', dépendances normales de l\'application) et des dépendances de production de `package-lock.json` (hors dépendances optionnelles natives de Node, non embarquées). Ne pas modifier à la main.');
  L.push('');
  L.push(`Composants : ${rust.length} crates Rust, ${npm.length} paquets npm.`);
  L.push('');
  L.push('## Polices IBM Plex (SIL Open Font License 1.1)');
  L.push('');
  L.push('Les fichiers de police IBM Plex Mono, IBM Plex Sans et IBM Plex Sans Condensed (formats WOFF et WOFF2, non modifiés) sont embarqués dans l\'interface. Copyright © 2017 IBM Corp. Licence SIL Open Font License, version 1.1, reproduite intégralement ci-dessous et dans `licenses/OFL-IBM-Plex.txt`. Les polices sont fournies via les paquets npm @fontsource.');
  L.push('');
  L.push('```text');
  L.push(fontLicense());
  L.push('```');
  L.push('');
  L.push('## Récapitulatif par licence déclarée');
  L.push('');
  L.push('| Licence (expression SPDX) | Composants |');
  L.push('|---|---|');
  for (const [l, n] of [...byLicense].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))) L.push(`| ${l.replace(/\|/g, '\\|')} | ${n} |`);
  L.push('');
  L.push('## Composants');
  L.push('');
  L.push('| Écosystème | Nom | Version | Licence | Source | Textes |');
  L.push('|---|---|---|---|---|---|');
  for (const p of all) {
    const refs = p.files.map((f) => `[${f.hash}](#texte-${f.hash})`).join(' ') || 'texte standard (voir ci-dessous)';
    L.push(`| ${p.eco} | ${p.name} | ${p.version} | ${p.license.replace(/\|/g, '\\|')} | ${p.url ?? ''} | ${refs} |`);
  }
  L.push('');
  if (missing.length) {
    L.push('## Composants sans fichier de licence dans leur paquet');
    L.push('');
    L.push('Ces paquets déclarent leur licence par expression SPDX sans livrer de fichier. Le texte de référence de la licence (MPL-2.0 officiel, ou texte MIT avec les auteurs déclarés dans le paquet) est reproduit dans la section suivante ; aucun avis de copyright n\'a été inventé.');
    L.push('');
    for (const p of missing) L.push(`- ${p.eco} ${p.name} ${p.version} : ${p.license}`);
    L.push('');
  }
  L.push('## Textes de licence');
  L.push('');
  for (const [h, { text, users }] of [...texts].sort((a, b) => a[1].users[0].localeCompare(b[1].users[0]))) {
    L.push(`### Texte ${h}`);
    L.push('<a id="texte-' + h + '"></a>');
    L.push('');
    L.push(`Utilisé par : ${users.join(', ')}.`);
    L.push('');
    L.push('```text');
    L.push(text.replace(/```/g, "'''"));
    L.push('```');
    L.push('');
  }
  return L.join('\n') + '\n';
}

/** Textes de référence des licences déclarées sans fichier dans le paquet. */
function referenceText(spdx, authors, known) {
  const who = authors.length ? `Titulaires des droits (auteurs déclarés dans le paquet) : ${authors.join(', ')}.` : '';
  if (spdx === 'MPL-2.0') {
    // Texte officiel livré par une autre dépendance MPL-2.0 du graphe (cssparser, dtoa-short...).
    return known.find((t) => t.startsWith('Mozilla Public License Version 2.0')) ?? null;
  }
  if (spdx === 'MIT') {
    return norm(`${who}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`);
  }
  return null;
}

function fontLicense() {
  const texts = FONT_PKGS.map((p) => norm(readFileSync(join(ROOT, 'node_modules', p, 'LICENSE'), 'utf8')));
  // Les trois fichiers ne diffèrent que par la liste des fichiers TTF dans l'avis de copyright.
  const body = texts[0].slice(texts[0].indexOf('This Font Software is licensed'));
  const notices = texts.map((t) => t.slice(0, t.indexOf('This Font Software is licensed')).trim());
  return [...notices, '', body].join('\n');
}

// ---------------------------------------------------------------- Écriture
const rust = rustPackages();
const npm = npmPackages();
const notices = render(rust, npm);
const outputs = [
  [join(ROOT, 'THIRD_PARTY_NOTICES.md'), notices],
  [join(ROOT, 'src-tauri/resources/licenses/THIRD_PARTY_NOTICES.md'), notices],
  [join(ROOT, 'src-tauri/resources/licenses/LICENSE.txt'), readFileSync(join(ROOT, 'LICENSE'), 'utf8')],
  [join(ROOT, 'src-tauri/resources/licenses/OFL-IBM-Plex.txt'), fontLicense() + '\n'],
];
let stale = [];
for (const [p, content] of outputs) {
  const cur = existsSync(p) ? readFileSync(p, 'utf8') : null;
  if (cur === content) continue;
  if (CHECK) stale.push(relative(ROOT, p));
  else {
    mkdirSync(dirname(p), { recursive: true });
    writeFileSync(p, content);
  }
}
console.log(`Avis de tiers : ${rust.length} crates, ${npm.length} paquets npm, ${(notices.length / 1024).toFixed(0)} Kio.`);
if (CHECK && stale.length) {
  console.error(`ÉCHEC : fichiers de licences à régénérer (node scripts/gen-notices.mjs) : ${stale.join(', ')}`);
  process.exit(1);
}
