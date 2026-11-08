// SPDX-License-Identifier: GPL-3.0-or-later
// Liste de contrôle d'intégration (§8.5) contre la VRAIE application (Linux, WebKitGTK, TeX Live).
// Exécuté par scripts/wd-real.mjs (tauri-driver + WebKitWebDriver sous Xvfb) :
//   CARTOUCHE_CONFIG_DIR=<tmp> DISPLAY=:99 tauri-driver --port 4444 &
//   node tests/e2e/fake-ollama.mjs 11434 &
//   node scripts/wd-real.mjs scripts/integration-real.mjs <dossier du projet de référence>
// Variables : SHOTS=<dossier> pour les captures, PROJECT=<dossier> (repris pour les écritures externes).
import { appendFileSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const PROJECT = process.env.PROJECT;
const SHOTS = process.env.SHOTS;
const results = [];
const check = (id, ok, evidence) => {
  results.push({ id, ok: !!ok, evidence });
  console.log(`${ok ? 'ok  ' : 'ÉCHEC'} [${id}] ${evidence}`);
};

export default async (wd) => {
  const $ = (js, args) => wd.exec(js, args);
  const T = (cmd, req) =>
    wd.execAsync(
      `const done = arguments[arguments.length - 1];
       window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1] ? { req: arguments[1] } : {})
         .then((r) => done({ ok: r }), (e) => done({ err: e }));`,
      [cmd, req ?? null],
    );
  const status = () => $(`return document.querySelector('.status')?.innerText.replace(/\\s+/g, ' ') ?? ''`);
  const waitFor = async (js, ms = 30000, args) => {
    const t0 = Date.now();
    for (;;) {
      const v = await $(js, args).catch(() => null);
      if (v) return v;
      if (Date.now() - t0 > ms) return null;
      await wd.sleep(200);
    }
  };
  const key = (k, mods = {}) =>
    $(`const t = document.activeElement || document.body;
       const o = Object.assign({ key: arguments[0], code: arguments[1], bubbles: true, cancelable: true }, arguments[2]);
       t.dispatchEvent(new KeyboardEvent('keydown', o)); t.dispatchEvent(new KeyboardEvent('keyup', o));`,
      [k, k.length === 1 ? `Key${k.toUpperCase()}` : k, mods]);
  // Journal des événements du cœur (listen natif ; pas de modification d'objets gelés).
  await waitFor(`return !!document.querySelector('.cm-content')`, 20000);
  await $(`window.__ev = [];
    const T = window.__TAURI_INTERNALS__;
    for (const e of ['fs://changed','compile://started','compile://finished','project://outline','env://item','pty://exit','settings://changed']) {
      const id = T.transformCallback((m) => window.__ev.push({ e, p: m.payload, t: Date.now() }));
      T.invoke('plugin:event|listen', { event: e, target: { kind: 'Any' }, handler: id });
    }`);
  const ev = (name) => $(`return window.__ev.filter((x) => x.e === arguments[0])`, [name]);
  const clearEv = () => $(`window.__ev.length = 0`);

  // ---------------------------------------------------------------- 1. démarrage, bootstrap, ipcVersion
  const boot = await T('app_bootstrap');
  check('1', boot.ok?.app?.ipcVersion === 1 && (await $(`return document.title`)) === 'Cartouche',
    `frontend réel (non simulé) démarré, app_bootstrap ok, ipcVersion = ${boot.ok?.app?.ipcVersion}, plateforme ${boot.ok?.app?.platform}`);

  // ---------------------------------------------------------------- 3. aucune commande "non implémenté"
  const recipes = await T('compile_recipes');
  check('3', Array.isArray(recipes.ok), `compile_recipes répond (${recipes.ok?.length} recettes) ; voir aussi la recherche textuelle`);

  // ---------------------------------------------------------------- 4. projet de référence
  const info = (await T('project_open', { path: PROJECT })).ok;
  await wd.sleep(1500);
  const tree = await $(`return [...document.querySelectorAll('.side .row .t')].map((x) => x.textContent).join('|')`);
  const tabs = await $(`return [...document.querySelectorAll('.tab')].map((x) => x.textContent).join('|')`);
  const st0 = await status();
  check('4', info?.root?.rootRel === 'rapport.tex' && /Dimensionnement/.test(tree) && /rapport\.tex/.test(tabs) && /Racine : rapport\.tex/.test(st0),
    `racine ${info?.root?.rootRel}, onglet "${tabs.slice(0, 40)}", Structure (${tree.split('|').length} lignes, dont "Dimensionnement de la motorisation"), barre d'état "Racine : rapport.tex"`);

  // ---------------------------------------------------------------- 7a. F5 (compilation manuelle réelle)
  await clearEv();
  await $(`document.querySelector('.cm-content').focus()`);
  await key('F5');
  const ok1 = await waitFor(`return /Compilé en/.test(document.querySelector('.status')?.innerText)`, 90000);
  const fin1 = await ev('compile://finished');
  check('7-F5', ok1 && fin1.length === 1 && fin1[0].p.status === 'success',
    `F5 : ${fin1.map((x) => `${x.p.status} ${x.p.durationMs} ms, recette ${x.p.recipe}, trigger ${x.p.trigger}`).join(' ; ')} ; barre d'état "${(await status()).match(/Compilé en[^A-Z]*/)?.[0] ?? '?'}"`);

  // ---------------------------------------------------------------- 9. PDF
  const canv = await waitFor(`return document.querySelectorAll('.pdf-page canvas').length`, 20000);
  const build1 = fin1[0]?.p?.pdf?.buildId;
  const url1 = fin1[0]?.p?.pdf?.url;
  const rng = await wd.execAsync(`const d = arguments[1]; fetch(arguments[0], { headers: { Range: 'bytes=0-99' } })
      .then(async (r) => d({ s: r.status, n: (await r.arrayBuffer()).byteLength, cr: r.headers.get('content-range') }), (e) => d({ e: String(e) }))`, [url1]);
  check('9-pdf', canv > 0 && rng.s === 206 && rng.n === 100,
    `${canv} canvas rendus ; ${url1} ; Range 0-99 : HTTP ${rng.s}, ${rng.n} octets, ${rng.cr}`);

  // Géométrie (bogue b) : la page ne passe jamais sous la règle verticale
  const g = await $(`const r = (e) => e.getBoundingClientRect(); const rv = r(document.querySelector('canvas.ruler.v'));
    const sc = document.querySelector('.pages'); const box = r(sc);
    return { rulerRight: rv.right, viewLeft: box.left, scrollLeft: sc.scrollLeft, fit: '${''}' }`);
  check('b-règle', g.viewLeft >= g.rulerRight,
    `zone des pages à x = ${g.viewLeft}, règle verticale jusqu'à x = ${g.rulerRight}, défilement horizontal ${g.scrollLeft} px`);

  // ---------------------------------------------------------------- 10. SyncTeX avant / inverse (IPC réel)
  const fw = await T('synctex_forward', { rel: 'sections/dimensionnement.tex', line: 18, column: 0 });
  const r0 = fw.ok?.rects?.[0];
  const inv = r0 ? await T('synctex_inverse', { buildId: build1, page: r0.page, x: r0.x + r0.width / 2, y: r0.y + r0.height / 2, wordHint: null }) : null;
  check('10-synctex', r0 && inv?.ok?.file?.rel === 'sections/dimensionnement.tex' && Math.abs(inv.ok.line - 18) <= 2,
    `avant ligne 18 : page ${r0?.page}, y = ${r0?.y?.toFixed(1)} pt ; inverse : ${inv?.ok?.file?.rel}:${inv?.ok?.line}`);

  // ---------------------------------------------------------------- 5. enregistrer : fs://changed external:false, une compilation save
  await clearEv();
  // Vraies frappes : Ctrl+Fin, saisie d'un commentaire, Ctrl+S (raccourci de l'application).
  const CTRL = '\uE009', END = '\uE010', ENTER = '\uE007';
  await $(`document.querySelector('.cm-content').focus()`);
  await wd.actions([[CTRL, END], ENTER, ...'% enregistrement'.split('')]);
  await wd.sleep(300);
  await wd.actions([[CTRL, 's']]);
  await waitFor(`return window.__ev.some((x) => x.e === 'compile://finished')`, 60000);
  await wd.sleep(2500);
  const fsc = await ev('fs://changed');
  const saves = (await ev('compile://started')).map((x) => x.p.trigger);
  const banner = await $(`return !!document.querySelector('.ext-banner, .banner.external, .disk-banner')`);
  const own = fsc.flatMap((x) => x.p.changes).filter((c) => c.rel === 'rapport.tex');
  const others = fsc.flatMap((x) => x.p.changes).filter((c) => c.rel !== 'rapport.tex').map((c) => `${c.rel} ${c.external}`);
  check('5', own.length > 0 && own.every((c) => c.external === false) && saves.filter((t) => t === 'save').length === 1 && !banner,
    `rapport.tex : fs://changed external = ${[...new Set(own.map((c) => c.external))]} ; autres changements ${JSON.stringify(others)} ; compilations démarrées ${JSON.stringify(saves)} ; bandeau ${banner ? 'présent' : 'absent'}`);

  // ---------------------------------------------------------------- 6. écriture externe
  await clearEv();
  const f = join(PROJECT, 'sections', 'introduction.tex');
  appendFileSync(f, '\n% ajout externe\n');
  await waitFor(`return window.__ev.some((x) => x.e === 'fs://changed' && x.p.changes.some((c) => c.external))`, 5000);
  const fse = await ev('fs://changed');
  check('6-externe', fse.some((x) => x.p.changes.some((c) => c.external && c.rel === 'sections/introduction.tex')),
    `écriture hors application : ${JSON.stringify(fse.map((x) => x.p).slice(0, 1)).slice(0, 160)}`);

  // ---------------------------------------------------------------- 12. écriture d'un agent : une seule compilation external
  await clearEv();
  for (let i = 0; i < 10; i++) {
    appendFileSync(f, `% agent ${i}\n`);
    await wd.sleep(120);
  }
  await waitFor(`return window.__ev.some((x) => x.e === 'compile://finished')`, 60000);
  await wd.sleep(4000);
  const ext = (await ev('compile://started')).map((x) => x.p.trigger);
  check('12', ext.filter((t) => t === 'external').length === 1,
    `rafale de 10 écritures en 1,2 s : compilations démarrées ${JSON.stringify(ext)}`);
  writeFileSync(f, readFileSync(f, 'utf8').replace(/\n% ajout externe\n(% agent \d+\n)*/, ''));

  // ---------------------------------------------------------------- 8. diagnostics (erreur réelle)
  const d = join(PROJECT, 'sections', 'commande.tex');
  const orig = readFileSync(d, 'utf8');
  const lines = orig.split('\n');
  lines.splice(4, 0, '\\undefinedcommand');
  writeFileSync(d, lines.join('\n'));
  await clearEv();
  await $(`document.querySelector('.cm-content').focus()`);
  await key('F5');
  await waitFor(`return window.__ev.some((x) => x.e === 'compile://finished' && x.p.trigger === 'manual')`, 90000);
  const fin2 = (await ev('compile://finished')).find((x) => x.p.trigger === 'manual')?.p;
  const diag = fin2?.diagnostics?.find((x) => x.severity === 'error');
  await $(`[...document.querySelectorAll('.btab')].find((b) => /Problèmes/.test(b.textContent))?.click()`);
  await wd.sleep(400);
  const prows = await $(`return document.querySelectorAll('.prow').length`);
  await $(`document.querySelector('.cm-content').focus()`);
  await key('F4');
  await wd.sleep(800);
  const activeTab = await $(`return document.querySelector('.tab.on')?.textContent ?? ''`);
  const lint = await $(`return document.querySelectorAll('.cm-lintRange-error').length`);
  const stale = await $(`return document.querySelector('.stale-banner')?.textContent ?? ''`);
  check('8', fin2?.status === 'failure' && diag?.file?.rel === 'sections/commande.tex' && diag?.line === 5 && prows > 0 && /commande\.tex/.test(activeTab) && lint > 0,
    `échec attendu : ${diag?.file?.rel}:${diag?.line} "${diag?.message?.slice(0, 40)}" ; ${prows} ligne(s) dans Problèmes ; F4 ouvre "${activeTab.trim()}" ; ${lint} soulignement(s) ; bandeau PDF "${stale.slice(0, 50)}"`);
  if (SHOTS) await wd.shot(join(SHOTS, 'real-1440x900-failure.png'));
  writeFileSync(d, orig);

  // ---------------------------------------------------------------- 7b. annulation sans processus résiduel
  await clearEv();
  await $(`document.querySelector('.cm-content').focus()`);
  await key('F5', { shiftKey: true });
  await waitFor(`return window.__ev.some((x) => x.e === 'compile://started')`, 10000);
  await wd.sleep(300);
  const job = (await ev('compile://started'))[0]?.p?.jobId;
  const t0 = Date.now();
  const cancel = await T('compile_cancel');
  await waitFor(`return window.__ev.some((x) => x.e === 'compile://finished')`, 5000);
  const fin3 = (await ev('compile://finished'))[0]?.p;
  check('7-annulation', cancel.ok !== undefined && fin3?.status === 'cancelled',
    `Shift+F5 (reconstruction) puis compile_cancel : statut ${fin3?.status} en ${Date.now() - t0} ms (processus résiduels vérifiés par le script appelant)`);

  // ---------------------------------------------------------------- 11. terminal (bogue a)
  await $(`[...document.querySelectorAll('.btab')].find((b) => /Terminal/.test(b.textContent))?.click()`);
  await wd.sleep(400);
  const profiles = (await T('pty_profiles')).ok ?? [];
  await $(`[...document.querySelectorAll('button')].find((b) => /^\\s*Shell\\s*$/.test(b.textContent))?.click()`);
  await waitFor(`return document.querySelector('.xterm')`, 10000);
  await wd.sleep(1500);
  const list = (await T('pty_list')).ok ?? [];
  // Saisie réelle dans xterm (UTF-8) : la commande écrit un fichier que l'on relit côté disque.
  await $(`document.querySelector('.xterm-helper-textarea')?.focus()`);
  // WebKitWebDriver synthétise « é » avec keyCode 0 (jamais produit par un vrai clavier) et xterm.js
  // l'ignore : la saisie reste en ASCII, « é€ » est produit par printf (octets UTF-8 en octal).
  await wd.actions([...`printf '\\303\\251\\342\\202\\254 %s\\n' "$TERM" > term-out.txt; printf '\\303\\251\\342\\202\\254\\n'`.split(''), '\uE007']);
  await wd.sleep(1500);
  let out = '';
  try { out = readFileSync(join(PROJECT, 'term-out.txt'), 'utf8').trim(); } catch { /* absent */ }
  // F5 depuis le terminal : liste blanche, compilation sans rechargement de la page
  await clearEv();
  const nav0 = await $(`return performance.getEntriesByType('navigation').length + ':' + (window.__bootCount ??= 1)`);
  await wd.actions(['\uE035']);
  await waitFor(`return window.__ev.some((x) => x.e === 'compile://started')`, 10000);
  const nav1 = await $(`return performance.getEntriesByType('navigation').length + ':' + window.__bootCount`);
  check('11-a', list.length >= 1 && out === 'é€ xterm-256color',
    `clic sur "Shell" : pty_spawn appelé, ${list.length} session(s) (${list.map((s) => s.profileId).join(', ')}) ; saisie réelle (printf de é€ et $TERM) : fichier "${out}" ; profils ${profiles.map((p) => `${p.id}${p.available ? '' : ' (grisé)'}`).join(', ')}`);
  check('11-F5', nav0 === nav1 && (await ev('compile://started')).length === 1,
    `F5 avec le focus dans le terminal : compilation ${(await ev('compile://started')).map((x) => x.p.trigger)}, pas de rechargement (${nav0} -> ${nav1})`);
  if (SHOTS) await wd.shot(join(SHOTS, 'real-1440x900-terminal.png'));

  // ---------------------------------------------------------------- 13. assistant (faux Ollama, UTF-8 coupé)
  const ost = (await T('ollama_status', { probe: true })).ok;
  const models = (await T('ollama_list_models')).ok ?? [];
  await $(`document.querySelector('.chat textarea')?.focus()`);
  await wd.actions([...'Bonjour'.split(''), '\uE007']);
  const doneTurn = await waitFor(`const a = [...document.querySelectorAll('.turn.ai')].pop(); return a && /jetons/.test(a.textContent) ? a.textContent : null`, 20000);
  const code = await $(`const c = [...document.querySelectorAll('.turn.ai .cblock .cm-content')].pop(); return c ? c.textContent : ''`);
  check('13-c', ost?.state === 'online' && models.length > 0 && /\{À\u00a0\\qty\{1000\}/.test(code) && !/Â/.test(doneTurn ?? '') && /12\u00a0€/.test(doneTurn ?? ''),
    `Ollama ${ost?.state}, ${models.length} modèle(s) ; flux /api/chat coupé au milieu de chaque caractère multi-octets : bloc de code "${code.trim().slice(0, 60)}", fin "${(doneTurn ?? '').match(/Coût[^.]*\./)?.[0]}", aucun "Â"`);
  if (SHOTS) {
    await $(`document.querySelector('.cm-content').focus()`);
    await wd.sleep(300);
    await wd.shot(join(SHOTS, 'real-1440x900-assistant.png'));
  }
};

export { results };
process.on('exit', () => {
  if (process.env.RESULTS) writeFileSync(process.env.RESULTS, JSON.stringify(results, null, 1));
});
