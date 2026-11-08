// SPDX-License-Identifier: GPL-3.0-or-later
// Compatibilité avec `app.security.freezePrototype: true` (tauri.conf.json).
//
// Tauri gèle `Object.prototype` avant tout script. Dans un module ES (mode strict), une affectation
// `obj.toString = f` sur un objet ordinaire hérite alors d'une propriété non modifiable et lève
// `TypeError: Attempted to assign to readonly property` (« override mistake »). xterm.js 6 et
// @xterm/addon-webgl font exactement cela à l'évaluation du module (`KeyCodeUtils.toString = ...`),
// ce qui faisait échouer l'import paresseux du terminal : aucun `pty_spawn` n'était jamais envoyé.
//
// La transformation crée d'abord une propriété propre modifiable, puis laisse l'affectation d'origine
// intacte : `X.toString=Y` devient `(Object.defineProperty(X,"toString",{...}),X).toString=Y`.

export const PROTO_NAMES = [
  'toString',
  'valueOf',
  'toLocaleString',
  'hasOwnProperty',
  'isPrototypeOf',
  'propertyIsEnumerable',
  'constructor',
];

// Identifiant simple, accès `.nom`, puis `=` qui n'est pas `==` ou `=>` (espaces tolérés).
const RE = new RegExp(String.raw`(^|[^\w$.])([A-Za-z_$][\w$]*)\.(${PROTO_NAMES.join('|')})\s*=(?![=>])`, 'g');

/** Réécrit les affectations sujettes à l'« override mistake ». Renvoie null si rien à faire. */
export function rewriteProtoAssignments(code) {
  RE.lastIndex = 0;
  if (!RE.test(code)) return null;
  RE.lastIndex = 0;
  return code.replace(
    RE,
    (_m, pre, obj, name) =>
      `${pre}(Object.defineProperty(${obj},"${name}",{value:void 0,writable:!0,configurable:!0,enumerable:!0}),${obj}).${name}=`,
  );
}

/** Nombre d'affectations restantes (contrôle du build, scripts/check-bundle.mjs). */
export function countProtoAssignments(code) {
  RE.lastIndex = 0;
  // Le minificateur replie `(defineProperty(x,...),x).n=` en `defineProperty(x,...),x.n=` : toujours sûr.
  return [...code.matchAll(RE)].filter((m) => {
    const before = code.slice(Math.max(0, m.index - 160), m.index + m[1].length);
    return !before.includes(`defineProperty(${m[2]},"${m[3]}"`);
  }).length;
}

/** Plugin Vite : réécrit chaque module JavaScript avant minification (build et développement ;
 *  les dépendances concernées sont exclues du pré-bundle, voir `optimizeDeps.exclude`). */
export function freezePrototypeCompat() {
  return {
    name: 'cartouche-freeze-prototype-compat',
    enforce: 'post',
    transform(code, id) {
      if (!/\.[cm]?[jt]sx?($|\?)/.test(id)) return null;
      const out = rewriteProtoAssignments(code);
      return out === null ? null : { code: out, map: null };
    },
  };
}
