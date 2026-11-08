// SPDX-License-Identifier: GPL-3.0-or-later
// Fumée de l'application RÉELLE par WebDriver (Windows : tauri-driver + msedgedriver ; Linux :
// tauri-driver + WebKitWebDriver). Exécuté par scripts/wd-real.mjs :
//   node scripts/wd-real.mjs tests/e2e/smoke-real.mjs
// Variables : HOSTILE=<copie de src-tauri/tests/fixtures/projects/hostile>, SHOTS=<dossier>.
// Vérifie : démarrage, contrat IPC (app_bootstrap), WIN-04 (pas de rechargement par F5), et qu'un projet
// hostile s'ouvre en mode restreint sans compilation ni terminal (B-1, B-2 de la revue).
import { existsSync } from 'node:fs';
import { join } from 'node:path';

const HOSTILE = process.env.HOSTILE;
const SHOTS = process.env.SHOTS;

export default async (wd) => {
  const failures = [];
  const check = (ok, msg) => {
    if (!ok) failures.push(msg);
    console.log(`${ok ? 'ok  ' : 'ÉCHEC'} ${msg}`);
  };
  const T = (cmd, req) =>
    wd.execAsync(
      `const done = arguments[arguments.length - 1];
       window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1] ? { req: arguments[1] } : {})
         .then((r) => done({ ok: r }), (e) => done({ err: e }));`,
      [cmd, req ?? null],
    );
  const waitFor = async (js, ms = 30000) => {
    const t0 = Date.now();
    while (Date.now() - t0 < ms) {
      if (await wd.exec(js)) return true;
      await wd.sleep(200);
    }
    return false;
  };

  check(await waitFor(`return !!document.querySelector('.app')`), 'interface montée');
  const boot = await T('app_bootstrap');
  check(boot.ok?.app?.ipcVersion === 1, `app_bootstrap : ipcVersion ${boot.ok?.app?.ipcVersion}, plateforme ${boot.ok?.app?.platform}`);
  const nav0 = await wd.exec(`return performance.getEntriesByType('navigation').length`);
  await wd.exec(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'F5', code: 'F5', bubbles: true }))`);
  await wd.sleep(500);
  check((await wd.exec(`return performance.getEntriesByType('navigation').length`)) === nav0, 'F5 ne recharge pas le webview');

  if (HOSTILE) {
    const open = await T('project_open', { path: HOSTILE });
    check(open.ok?.trust === 'unknown', `projet hostile : confiance ${open.ok?.trust}`);
    check(open.ok?.trustReasons?.includes('projectSettings'), `raisons : ${JSON.stringify(open.ok?.trustReasons)}`);
    const s = await T('settings_get');
    check(s.ok?.effective['compile.compileOnOpen'] === false, 'compileOnOpen du projet ignoré');
    check(JSON.stringify(s.ok?.effective['compile.extraArgs']) === '[]', 'extraArgs du projet ignorés');
    await wd.sleep(2000);
    const st = await T('compile_status');
    check(!st.ok?.running && !st.ok?.last, 'aucune compilation lancée à l\'ouverture');
    const pty = await T('pty_list');
    check(Array.isArray(pty.ok) && pty.ok.length === 0, `aucun terminal lancé (${pty.ok?.length})`);
    // Canal de sortie au format de @tauri-apps/api (Channel sérialisé en `__CHANNEL__:<id>`).
    const spawn = await wd.execAsync(
      `const done = arguments[arguments.length - 1];
       const id = window.__TAURI_INTERNALS__.transformCallback(() => {});
       window.__TAURI_INTERNALS__.invoke('pty_spawn', { req: arguments[0], onData: '__CHANNEL__:' + id })
         .then((r) => done({ ok: r }), (e) => done({ err: e }));`,
      [{ profileId: 'cmd', cols: 80, rows: 24, argsOverride: process.platform === 'win32' ? ['/c', 'echo x> PWNED_TERMINAL'] : ['-c', 'touch PWNED_TERMINAL'] }],
    );
    check(spawn.err?.code === 'restricted', `argsOverride arbitraire refusé (${spawn.err?.code ?? JSON.stringify(spawn)})`);
    check(!existsSync(join(HOSTILE, 'PWNED_TERMINAL')), 'aucun fichier témoin créé');
  }
  if (SHOTS) await wd.shot(join(SHOTS, 'e2e-smoke.png'));
  if (failures.length) throw new Error(`${failures.length} échec(s) : ${failures.join(' ; ')}`);
};
