// SPDX-License-Identifier: GPL-3.0-or-later
// Fumée du frontend en mode simulé (VITE_IPC_MOCK=1) avec Chromium, et captures d'écran de recette.
// Prérequis : `npm run build:mock`. Le script lance lui-même `vite preview` sur dist-mock (port 4173),
// sauf si BASE_URL désigne un serveur déjà démarré.
// Usage : node scripts/smoke-mock.mjs [--shots]   (CHROME=/chemin/chrome ; Chrome ou Edge détectés)
import { chromium } from 'playwright-core';
import { mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { findBrowser } from './browser.mjs';

const SHOTS = process.argv.includes('--shots');
const OUT = fileURLToPath(new URL('../docs/screenshots/', import.meta.url));
mkdirSync(OUT, { recursive: true });
const exe = findBrowser();
if (!exe) {
  console.error('Aucun Chrome, Chromium ou Edge trouvé : définir CHROME=/chemin/vers/chrome.');
  process.exit(1);
}
let preview = null;
if (!process.env.BASE_URL) {
  const { preview: vitePreview } = await import('vite');
  preview = await vitePreview({ build: { outDir: 'dist-mock' }, preview: { port: 4173, strictPort: true, host: '127.0.0.1' }, logLevel: 'warn' });
}
const BASE = process.env.BASE_URL ?? 'http://127.0.0.1:4173/';

const browser = await chromium.launch({ executablePath: exe, args: ['--no-sandbox', '--font-render-hinting=none', '--disable-gpu'] });
const failures = [];
const check = (cond, msg) => {
  if (!cond) failures.push(msg);
  console.log(`${cond ? 'ok  ' : 'ÉCHEC'} ${msg}`);
};

async function page(w, h, theme, scenario = 'compileSuccess') {
  const ctx = await browser.newContext({ viewport: { width: w, height: h }, colorScheme: theme, deviceScaleFactor: 1 });
  const p = await ctx.newPage();
  const errors = [];
  p.on('pageerror', (e) => errors.push(String(e)));
  p.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  await p.addInitScript(() => localStorage.clear());
  await p.goto(`${BASE}?scenario=${scenario}`);
  await p.waitForSelector('.app', { timeout: 15000 });
  return { p, ctx, errors };
}
const wait = (p, ms) => p.waitForTimeout(ms);
const shot = async (p, name) => { if (SHOTS) await p.screenshot({ path: `${OUT}${name}.png` }); };

// ---------------------------------------------------------------- scénario principal à 1440 x 900
{
  const { p, ctx, errors } = await page(1440, 900, 'dark');
  await p.waitForSelector('.cm-content', { timeout: 15000 });
  check(await p.locator('.tab.on').first().textContent().then((t) => t?.includes('rapport.tex')), 'onglet racine rapport.tex ouvert');
  check(await p.locator('.side .row .t', { hasText: 'Dimensionnement de la motorisation' }).count() > 0, 'Structure : chapitre Dimensionnement listé');
  await p.waitForSelector('.pdf-page canvas', { timeout: 15000 });
  check(true, 'PDF existant rendu (canvas)');
  check(await p.locator('.chat').count() === 1, 'assistant en colonne à 1440 px');
  // Ouvrir dimensionnement.tex par la Structure et compiler (F5)
  await p.locator('.side .row .t', { hasText: 'Dimensionnement de la motorisation' }).first().click();
  await wait(p, 300);
  check(await p.locator('.tab.on').textContent().then((t) => t?.includes('dimensionnement.tex')), 'clic Structure : dimensionnement.tex actif');
  await p.keyboard.press('F5');
  await wait(p, 60);
  check(await p.locator('.status .cell .spin, .btn.stop').count() > 0, 'F5 : retour visuel immédiat (Arrêter, anneau)');
  await p.waitForFunction(() => document.querySelector('.status')?.textContent?.includes('Compilé en'), null, { timeout: 8000 });
  check(true, 'compilation réussie : "Compilé en" dans la barre d\'état');
  // SyncTeX avant : Ctrl+Alt+J à la ligne 18 (équation)
  await p.locator('.cm-content').click();
  await p.evaluate(() => {
    const v = document.querySelector('.cm-editor');
    void v;
  });
  await p.keyboard.press('Control+Home');
  for (let i = 0; i < 17; i++) await p.keyboard.press('ArrowDown');
  await p.keyboard.press('Control+Alt+KeyJ');
  await wait(p, 250);
  check(await p.locator('.pdf-overlay .sync').count() > 0, 'SyncTeX avant : repère visible dans le PDF');
  await shot(p, '1440x900-dark-synctex');
  // Ctrl+clic au centre du repère : SyncTeX inverse
  const box = await p.locator('.pdf-overlay .sync').first().boundingBox();
  if (box) {
    await p.keyboard.press('Control+Home');
    await p.keyboard.down('Control');
    await p.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await p.keyboard.up('Control');
    await wait(p, 300);
    const ln = await p.locator('.status').textContent();
    check(/Ln 1[789],/.test(ln ?? ''), `SyncTeX inverse : curseur ramené vers la ligne 18 (${ln?.match(/Ln \d+/)?.[0]})`);
  }
  // Terminal : ouvrir PowerShell, taper une commande
  await p.keyboard.press('Control+Backquote');
  await p.waitForSelector('.xterm', { timeout: 8000 });
  await wait(p, 300);
  await p.keyboard.type('echo bonjour');
  await p.keyboard.press('Enter');
  await wait(p, 200);
  check(await p.evaluate(() => (window).__cartoucheTerm?.text().includes('bonjour')), 'terminal simulé : écho de la saisie (xterm.js)');
  // F5 dans le terminal ne recharge pas la page et lance la compilation
  const nav0 = await p.evaluate(() => performance.getEntriesByType('navigation').length);
  await p.keyboard.press('F5');
  await wait(p, 80);
  check(await p.evaluate(() => performance.getEntriesByType('navigation').length) === nav0 && (await p.locator('.btn.stop').count()) > 0, 'F5 dans le terminal : compilation, pas de rechargement');
  await p.waitForFunction(() => document.querySelector('.status')?.textContent?.includes('Compilé en'), null, { timeout: 8000 });
  // Assistant : envoyer un message (Ctrl+Alt+I n'est pas dans la liste blanche du terminal : on revient à l'éditeur)
  await p.locator('.cm-content').first().click();
  await p.keyboard.press('Control+Alt+KeyI');
  await wait(p, 200);
  await p.keyboard.type('Ajoute une colonne au tableau des moteurs');
  await p.keyboard.press('Enter');
  await p.waitForSelector('.cblock', { timeout: 10000 });
  await p.waitForFunction(() => !document.querySelector('.chat .caret'), null, { timeout: 15000 });
  check(await p.locator('.turn.ai .cblock').count() > 0, 'assistant : réponse en flux avec bloc latex');
  check(await p.locator('.stats').first().textContent().then((t) => /jetons/.test(t ?? '')), 'assistant : pied de statistiques');
  await shot(p, '1440x900-dark');
  // Appliquer en diff puis tout accepter
  await p.locator('.turn.ai .cblock .btn.primary').first().click();
  await wait(p, 300);
  check(await p.locator('.hunkbar.top').count() === 1, 'Appliquer en diff : barre de diff ouverte');
  await shot(p, '1440x900-dark-diff');
  await p.keyboard.press('Control+Shift+KeyY');
  await wait(p, 200);
  check(await p.locator('.hunkbar.top').count() === 0 && (await p.locator('.tab.on .x.dirty').count()) === 1, 'Ctrl+Shift+Y : diff accepté, tampon sale');
  // Palette
  await p.keyboard.press('Control+Shift+KeyP');
  await p.waitForSelector('.palette', { timeout: 3000 });
  await p.keyboard.type('mode focus');
  check(await p.locator('.pal-row.on .pal-label').textContent().then((t) => t?.includes('Mode focus')), 'palette : recherche floue');
  await p.keyboard.press('Escape');
  await p.keyboard.press('Control+KeyP');
  await p.keyboard.type('comm');
  check(await p.locator('.pal-row.on .pal-label').textContent().then((t) => t?.includes('commande')), 'ouverture rapide : commande.tex');
  await p.keyboard.press('Escape');
  check(errors.length === 0, `aucune erreur JavaScript (${errors.slice(0, 3).join(' | ')})`);
  await ctx.close();
}

// ---------------------------------------------------------------- échec de compilation
{
  const { p, ctx, errors } = await page(1440, 900, 'light', 'compileFailure');
  await p.waitForSelector('.cm-content', { timeout: 15000 });
  await p.waitForSelector('.pdf-page canvas', { timeout: 15000 });
  await p.keyboard.press('F5');
  await p.waitForFunction(() => document.querySelector('.status')?.textContent?.includes('Échec'), null, { timeout: 8000 });
  check(true, 'compileFailure : "Échec" dans la barre d\'état');
  check(await p.locator('.stale-banner').textContent().then((t) => t?.includes('dernière compilation réussie')), 'dernier PDF valide conservé avec bandeau');
  await p.locator('.btab', { hasText: 'Problèmes' }).click();
  await wait(p, 200);
  check(await p.locator('.prow').count() > 0, 'Problèmes listés');
  await p.locator('.cm-content').first().click();
  await p.keyboard.press('F4');
  await wait(p, 400);
  check(await p.locator('.tab.on').textContent().then((t) => t?.includes('dimensionnement.tex')), 'F4 : premier problème ouvert');
  await wait(p, 600);
  await shot(p, '1440x900-light-failure');
  check(errors.length === 0, `aucune erreur JavaScript (${errors.slice(0, 3).join(' | ')})`);
  await ctx.close();
}

// ---------------------------------------------------------------- 1366 x 768 : assistant en onglet
for (const theme of ['dark', 'light']) {
  const { p, ctx, errors } = await page(1366, 768, theme);
  await p.waitForSelector('.cm-content', { timeout: 15000 });
  await p.waitForSelector('.pdf-page canvas', { timeout: 15000 });
  check(await p.locator('.dtab', { hasText: 'Assistant' }).count() === 1, `1366 ${theme} : assistant en onglet du dock`);
  await wait(p, 300);
  await shot(p, `1366x768-${theme}`);
  await p.locator('.dtab', { hasText: 'Assistant' }).click();
  await wait(p, 400);
  await shot(p, `1366x768-${theme}-assistant`);
  check(errors.length === 0, `aucune erreur JavaScript (${errors.slice(0, 3).join(' | ')})`);
  await ctx.close();
}
// 1440 clair
{
  const { p, ctx } = await page(1440, 900, 'light');
  await p.waitForSelector('.pdf-page canvas', { timeout: 15000 });
  await p.locator('.side .row .t', { hasText: 'Dimensionnement de la motorisation' }).first().click();
  await wait(p, 300);
  await p.keyboard.press('Control+Backquote');
  await p.waitForSelector('.xterm', { timeout: 8000 });
  await p.locator('.launch button', { hasText: 'Claude Code' }).click();
  await wait(p, 400);
  await p.keyboard.type('Corrige les unités');
  await p.keyboard.press('Enter');
  await wait(p, 2500);
  check(await p.locator('.banner').first().textContent().then((t) => t?.includes('claude')).catch(() => false), 'agent : fichier rechargé avec bandeau "Modifié sur le disque par claude"');
  check(await p.locator('.cm-agentMark').count() > 0, 'agent : barre de gouttière sur les lignes modifiées');
  await p.waitForFunction(() => document.querySelector('.status')?.textContent?.includes('Compil'), null, { timeout: 8000 });
  await wait(p, 2500);
  await shot(p, '1440x900-light');
  await ctx.close();
}

// ---------------------------------------------------------------- états secondaires
{
  const { p, ctx } = await page(1440, 900, 'dark', 'firstRun');
  await p.waitForSelector('.ob', { timeout: 10000 });
  await wait(p, 2600);
  check(await p.locator('.det tbody tr').count() >= 8, 'onboarding : lignes d\'environnement apparues');
  await shot(p, 'onboarding-dark');
  await ctx.close();
}
{
  const { p, ctx } = await page(1440, 900, 'light', 'ollamaOffline,noTex');
  await p.waitForSelector('.cm-content', { timeout: 15000 });
  await wait(p, 500);
  check(await p.locator('.chat .empty-t').textContent().then((t) => t?.includes('Ollama ne répond pas')), 'Ollama hors ligne : état vide de l\'assistant');
  check(await p.locator('.notex').count() === 1, 'aucune distribution TeX : encadré du volet PDF');
  await shot(p, 'states-offline-notex-light');
  await ctx.close();
}
{
  const { p, ctx } = await page(1440, 900, 'dark', 'welcome');
  await p.waitForSelector('.welcome', { timeout: 10000 });
  await wait(p, 400);
  await shot(p, 'welcome-dark');
  await ctx.close();
}
{
  const { p, ctx } = await page(1440, 900, 'light');
  await p.waitForSelector('.cm-content', { timeout: 15000 });
  await p.keyboard.press('Control+Comma');
  await p.waitForSelector('.set', { timeout: 5000 });
  await wait(p, 300);
  check(await p.locator('.srow').count() > 5, 'Réglages : catégorie Compilation affichée');
  await shot(p, 'settings-light');
  await ctx.close();
}

await browser.close();
await preview?.close();
console.log(failures.length ? `\n${failures.length} échec(s)` : '\nFumée : tout est vert.');
process.exit(failures.length ? 1 : 0);
