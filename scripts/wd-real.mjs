// SPDX-License-Identifier: GPL-3.0-or-later
// Pilotage de la VRAIE application par WebDriver : tauri-driver + WebKitWebDriver (Linux) ou
// msedgedriver (Windows, CARTOUCHE_BIN=target\debug\cartouche.exe par défaut).
// Usage : Xvfb :99 & ; tauri-driver --port 4444 & ; DISPLAY=:99 node scripts/wd-real.mjs <script.mjs> [args]
// Le script importé exporte `default async (wd) => {}` ; `wd` expose exec(js), execAsync(js), shot(file), sleep(ms).
import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const BASE = process.env.WD_URL ?? 'http://127.0.0.1:4444';
const APP = resolve(process.env.CARTOUCHE_BIN ?? (process.platform === 'win32' ? 'target/debug/cartouche.exe' : 'target/debug/cartouche'));

async function http(method, path, body) {
  const r = await fetch(BASE + path, {
    method,
    headers: { 'content-type': 'application/json' },
    body: body ? JSON.stringify(body) : undefined,
  });
  const j = await r.json();
  if (j.value && j.value.error) throw new Error(`${j.value.error}: ${j.value.message}`);
  return j.value;
}

const appArgs = process.argv.slice(3);
const s = await http('POST', '/session', {
  capabilities: { alwaysMatch: { 'tauri:options': { application: APP, args: appArgs } } },
});
const sid = s.sessionId;
const wd = {
  sleep: (ms) => new Promise((r) => setTimeout(r, ms)),
  exec: (script, args = []) => http('POST', `/session/${sid}/execute/sync`, { script, args }),
  execAsync: (script, args = []) => http('POST', `/session/${sid}/execute/async`, { script, args }),
  async shot(file) {
    const b64 = await http('GET', `/session/${sid}/screenshot`);
    writeFileSync(file, Buffer.from(b64, 'base64'));
  },
  async click(css) {
    const el = await http('POST', `/session/${sid}/element`, { using: 'css selector', value: css });
    const id = Object.values(el)[0];
    await http('POST', `/session/${sid}/element/${id}/click`, {});
  },
  async keys(text) {
    const el = await http('GET', `/session/${sid}/element/active`);
    const id = Object.values(el)[0];
    await http('POST', `/session/${sid}/element/${id}/value`, { text });
  },
  /** Vraies frappes clavier (W3C Actions) : `seq` est une liste de touches ; '\uE009' = Ctrl, etc. */
  async actions(seq) {
    const down = [];
    const acts = [];
    for (const k of seq) {
      if (Array.isArray(k)) {
        for (const m of k) acts.push({ type: 'keyDown', value: m });
        for (const m of [...k].reverse()) acts.push({ type: 'keyUp', value: m });
      } else {
        acts.push({ type: 'keyDown', value: k }, { type: 'keyUp', value: k });
      }
    }
    void down;
    await http('POST', `/session/${sid}/actions`, { actions: [{ type: 'key', id: 'kbd', actions: acts }] });
    await http('DELETE', `/session/${sid}/actions`).catch(() => undefined);
  },
  async setSize(w, h) {
    await http('POST', `/session/${sid}/window/rect`, { width: w, height: h });
  },
};
let code = 0;
try {
  const mod = await import(pathToFileURL(resolve(process.argv[2])).href);
  await mod.default(wd);
} catch (e) {
  console.error('ÉCHEC', e);
  code = 1;
} finally {
  await http('DELETE', `/session/${sid}`).catch(() => undefined);
}
process.exit(code);
