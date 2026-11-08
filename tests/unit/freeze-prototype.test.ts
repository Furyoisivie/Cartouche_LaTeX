// SPDX-License-Identifier: GPL-3.0-or-later
// Bogue d'intégration a : sous `freezePrototype: true`, l'import de xterm.js levait
// "Attempted to assign to readonly property" et le terminal ne lançait jamais `pty_spawn`.
import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { countProtoAssignments, rewriteProtoAssignments } from '../../scripts/freeze-prototype-compat.mjs';

/** Exécute `code` en mode strict dans un contexte où Object.prototype est gelé, comme Tauri. */
function runFrozen(code: string): unknown {
  return runInNewContext(`'use strict'; Object.freeze(Object.prototype); ${code}`);
}

const SAMPLE = 'var K;(o=>{function s(l){return "k"+l}o.toString=s;o.valueOf=function(){return 1}})(K||={}); K.toString(2)';

describe('compatibilité freezePrototype', () => {
  it("reproduit l'échec sans réécriture", () => {
    expect(() => runFrozen(SAMPLE)).toThrow(/read.?only|Cannot assign/i);
  });

  it('la réécriture conserve le comportement', () => {
    const out = rewriteProtoAssignments(SAMPLE) as string;
    expect(out).not.toBeNull();
    expect(runFrozen(out)).toBe('k2');
    expect(countProtoAssignments(out)).toBe(0);
    expect(runFrozen(rewriteProtoAssignments('var o = {}; o.toString = () => "x"; String(o)') as string)).toBe('x');
  });

  it("ne touche ni aux comparaisons, ni aux chaînes, ni aux commentaires, ni aux propriétés voisines", () => {
    const src = 'a.toString==b; c.valueOf === d; i.toStringX=1; var s="o.toString=1"; // p.toString = 2\n/* q.valueOf=3 */ var t=`r.toString=${1}`;';
    expect(rewriteProtoAssignments(src)).toBeNull();
  });

  it('couvre les accès chaînés, calculés et Object.assign (I-5)', () => {
    const cases: [string, unknown][] = [
      ['var a={b:{}}; a.b.toString=()=>"x"; String(a.b)', 'x'],
      ['var o={}; o["toString"]=function(){return "y"}; String(o)', 'y'],
      ['var o=Object.assign({}, {toString(){return "z"}}); String(o)', 'z'],
      ['var src={valueOf(){return 7}}; var o=Object.assign({}, src); +o', 7],
      ['class K{}; K.prototype.toString=function(){return "k"}; String(new K())', 'k'],
    ];
    for (const [code, want] of cases) {
      expect(() => runFrozen(code), code).toThrow(/read.?only|Cannot assign/i);
      const out = rewriteProtoAssignments(code) as string;
      expect(out, code).not.toBeNull();
      expect(runFrozen(out), code).toBe(want);
      expect(countProtoAssignments(out), code).toBe(0);
    }
  });

  it("conserve le comportement sur un objet sans prototype", () => {
    const code = 'var o=Object.create(null); o.toString=()=>"n"; o.toString()';
    expect(runFrozen(rewriteProtoAssignments(code) as string)).toBe('n');
  });

  it('idempotent : un module déjà réécrit ne change plus', () => {
    const once = rewriteProtoAssignments(SAMPLE) as string;
    expect(rewriteProtoAssignments(once)).toBeNull();
  });

  it('le code réel de xterm.js et de son addon WebGL est corrigé', () => {
    for (const f of ['node_modules/@xterm/xterm/lib/xterm.mjs', 'node_modules/@xterm/addon-webgl/lib/addon-webgl.mjs']) {
      const src = readFileSync(f, 'utf8');
      expect(countProtoAssignments(src), f).toBeGreaterThan(0);
      expect(countProtoAssignments(rewriteProtoAssignments(src) as string), f).toBe(0);
    }
  });
});
