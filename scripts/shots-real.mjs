// SPDX-License-Identifier: GPL-3.0-or-later
// Captures de l'application RÉELLE (WebKitGTK, TeX Live, faux Ollama) pour docs/screenshots/.
// Exécuté par scripts/wd-real.mjs ; variables : PROJECT, OUT, THEME (dark|light), W, H.
import { join } from 'node:path';

export default async (wd) => {
  const OUT = process.env.OUT;
  const theme = process.env.THEME ?? 'dark';
  const W = Number(process.env.W ?? 1440);
  const H = Number(process.env.H ?? 900);
  const $ = (js, a) => wd.exec(js, a);
  const T = (cmd, req) =>
    wd.execAsync(`const d = arguments[arguments.length - 1];
      window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1] ? { req: arguments[1] } : {}).then((r) => d({ ok: r }), (e) => d({ err: e }));`, [cmd, req ?? null]);
  const waitFor = async (js, ms = 30000) => {
    const t0 = Date.now();
    while (Date.now() - t0 < ms) {
      if (await $(js).catch(() => null)) return true;
      await wd.sleep(200);
    }
    return false;
  };
  await waitFor(`return !!document.querySelector('.cm-content')`);
  await wd.setSize(W, H);
  await T('settings_set', { scope: 'user', patch: { 'appearance.theme': theme } });
  await wd.sleep(800);
  // Compiler, puis ouvrir dimensionnement.tex par la Structure
  await $(`document.querySelector('.cm-content').focus()`);
  await wd.actions(['']);
  await waitFor(`return /Compilé en/.test(document.querySelector('.status')?.innerText)`, 90000);
  await waitFor(`return document.querySelectorAll('.pdf-page canvas').length`);
  await $(`[...document.querySelectorAll('.side .row .t')].find((x) => /Dimensionnement de la motorisation/.test(x.textContent))?.click()`);
  await wd.sleep(800);
  // SyncTeX avant ligne 18 (Ctrl+Alt+J) : la page 5 vient dans le volet PDF
  await $(`document.querySelector('.cm-content').focus()`);
  await wd.actions([['', '']]);
  for (let i = 0; i < 17; i++) await wd.actions(['']);
  await wd.actions([['', '', 'j']]);
  await wd.sleep(400);
  const wide = W >= 1400;
  if (wide) {
    await $(`document.querySelector('.chat textarea')?.focus()`);
    await wd.actions([...'Bonjour'.split(''), '']);
    await waitFor(`const a = [...document.querySelectorAll('.turn.ai')].pop(); return a && /jetons/.test(a.textContent)`, 20000);
    await wd.sleep(600);
  }
  await $(`document.querySelector('.cm-content').focus()`);
  await wd.sleep(1500);
  await wd.shot(join(OUT, `${W}x${H}-${theme}.png`));
};
