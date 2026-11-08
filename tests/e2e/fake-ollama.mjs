// SPDX-License-Identifier: GPL-3.0-or-later
// Faux serveur Ollama (§7.6) : /api/version, /api/tags, /api/show, /api/ps, /api/chat en flux NDJSON.
// Le flux de /api/chat est volontairement découpé AU MILIEU des caractères multi-octets (espace insécable
// U+00A0, « À », « € ») pour vérifier le décodage UTF-8 de bout en bout (bogue d'intégration c).
// Usage : node tests/e2e/fake-ollama.mjs [port]   (défaut 11434)
import { createServer } from 'node:http';

const port = Number(process.argv[2] ?? 11434);
const MODEL = 'qwen3.5:9b';
export const REPLY =
  'Voici le tableau :\n\n```latex\n  Référence & {Masse (\\unit{g})} & {À \\qty{1000}{tr/min}} \\\\\n```\n\nCoût estimé : 12 €.';

const json = (res, v) => {
  res.writeHead(200, { 'content-type': 'application/json' });
  res.end(JSON.stringify(v));
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Coupe un tampon d'octets en morceaux dont chaque frontière tombe dans un caractère multi-octet. */
export function splitInsideMultibyte(buf) {
  const cuts = [];
  for (let i = 1; i < buf.length; i++) if ((buf[i] & 0xc0) === 0x80 && (buf[i - 1] & 0xc0) === 0xc0) cuts.push(i);
  const out = [];
  let at = 0;
  for (const c of cuts) {
    out.push(buf.subarray(at, c));
    at = c;
  }
  out.push(buf.subarray(at));
  return out;
}

createServer(async (req, res) => {
  let body = '';
  for await (const c of req) body += c;
  const url = req.url ?? '';
  if (url === '/api/version') return json(res, { version: '0.13.0' });
  if (url === '/api/tags')
    return json(res, { models: [{ name: MODEL, model: MODEL, digest: 'fake1', size: 6_600_000_000, modified_at: '2026-11-01T10:00:00Z', details: { family: 'qwen35', parameter_size: '9B', quantization_level: 'Q4_K_M' } }] });
  if (url === '/api/show') return json(res, { capabilities: ['completion', 'tools'], template: '{{ .Prompt }}', model_info: { 'qwen35.context_length': 262144 } });
  if (url === '/api/ps') return json(res, { models: [{ name: MODEL, size: 7_000_000_000, size_vram: 7_000_000_000, expires_at: '2026-11-08T23:00:00Z' }] });
  if (url === '/api/chat') {
    res.writeHead(200, { 'content-type': 'application/x-ndjson' });
    // Deltas de 7 caractères, chacun une ligne NDJSON ; puis on envoie les octets en coupant dans les caractères.
    const parts = REPLY.match(/[\s\S]{1,7}/g);
    let nd = '';
    for (const p of parts) nd += JSON.stringify({ model: MODEL, message: { role: 'assistant', content: p }, done: false }) + '\n';
    nd += JSON.stringify({ model: MODEL, message: { role: 'assistant', content: '' }, done: true, done_reason: 'stop', prompt_eval_count: 120, eval_count: 40, eval_duration: 400_000_000, prompt_eval_duration: 50_000_000, load_duration: 0, total_duration: 500_000_000 }) + '\n';
    // JSON.stringify garde les caractères non ASCII tels quels : ils sont donc encodés sur plusieurs octets.
    for (const chunk of splitInsideMultibyte(Buffer.from(nd, 'utf8'))) {
      res.write(chunk);
      await sleep(15);
    }
    return res.end();
  }
  res.writeHead(404).end();
}).listen(port, '127.0.0.1', () => console.log(`faux Ollama sur 127.0.0.1:${port}`));
