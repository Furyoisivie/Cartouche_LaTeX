// SPDX-License-Identifier: GPL-3.0-or-later
// Génère les fixtures du backend simulé à partir du projet de démonstration :
//   src/ipc/mock/assets/demo.pdf        PDF réel compilé par pdflatex
//   src/ipc/mock/synctex.json           table SyncTeX (ligne -> rectangles) obtenue avec `synctex view`
//   src/ipc/mock/demo.log.txt           journal brut de la compilation
// Usage : node scripts/gen-mock-fixtures.mjs   (nécessite pdflatex et synctex dans le PATH)
import { execFileSync } from 'node:child_process';
import { cpSync, mkdtempSync, readFileSync, readdirSync, statSync, writeFileSync, copyFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { tmpdir } from 'node:os';

const here = new URL('..', import.meta.url).pathname;
const projectDir = join(here, 'src/ipc/mock/project');
const outDir = join(here, 'src/ipc/mock');
const build = mkdtempSync(join(tmpdir(), 'cartouche-fixture-'));
cpSync(projectDir, build, { recursive: true });

const run = () => {
  try {
    execFileSync('pdflatex', ['-synctex=1', '-interaction=nonstopmode', '-file-line-error', 'rapport.tex'], {
      cwd: build,
      stdio: 'pipe',
    });
  } catch {
    // nonstopmode peut rendre un code non nul (avertissements) : le PDF est vérifié ensuite
  }
};
run();
run();
copyFileSync(join(build, 'rapport.pdf'), join(outDir, 'assets/demo.pdf'));
writeFileSync(join(outDir, 'demo.log.txt'), readFileSync(join(build, 'rapport.log'), 'utf8'));

function walk(dir) {
  const out = [];
  for (const n of readdirSync(dir)) {
    const p = join(dir, n);
    if (statSync(p).isDirectory()) out.push(...walk(p));
    else if (n.endsWith('.tex')) out.push(p);
  }
  return out;
}

const forward = {};
for (const abs of walk(build)) {
  const rel = relative(build, abs).split('\\').join('/');
  const lines = readFileSync(abs, 'utf8').split('\n').length;
  const table = {};
  for (let line = 1; line <= lines; line++) {
    let out = '';
    try {
      out = execFileSync('synctex', ['view', '-i', `${line}:0:${rel}`, '-o', 'rapport.pdf'], { cwd: build }).toString();
    } catch {
      continue;
    }
    const rects = [];
    for (const block of out.split('Output:').slice(1)) {
      const get = (k) => {
        const m = block.match(new RegExp(`^${k}:([-0-9.]+)`, 'm'));
        return m ? Number(m[1]) : NaN;
      };
      const page = get('Page');
      const h = get('h');
      const v = get('v');
      const W = get('W');
      const H = get('H');
      if ([page, h, v, W, H].some(Number.isNaN) || W <= 0) continue;
      rects.push({ page, x: +h.toFixed(2), y: +(v - H).toFixed(2), width: +W.toFixed(2), height: +(H + 2).toFixed(2) });
    }
    const seen = new Set();
    const uniq = rects.filter((r) => {
      const k = `${r.page}:${r.x}:${r.y}:${r.width}:${r.height}`;
      if (seen.has(k) || r.height < 3) return false;
      seen.add(k);
      return true;
    });
    if (uniq.length) table[line] = uniq;
  }
  forward[rel] = table;
}
writeFileSync(join(outDir, 'synctex.json'), JSON.stringify(forward));
console.log('fixtures écrites :', Object.keys(forward).length, 'fichiers source');
