// SPDX-License-Identifier: GPL-3.0-or-later
// Compatibilité avec `app.security.freezePrototype: true` (tauri.conf.json).
//
// Tauri gèle `Object.prototype` avant tout script. Dans un module ES (mode strict), une affectation
// `obj.toString = f` sur un objet ordinaire hérite alors d'une propriété non modifiable et lève
// `TypeError: Attempted to assign to readonly property` (« override mistake »). xterm.js 6 et
// @xterm/addon-webgl font exactement cela à l'évaluation du module (`KeyCodeUtils.toString = ...`),
// ce qui faisait échouer l'import paresseux du terminal : aucun `pty_spawn` n'était jamais envoyé.
//
// Réécriture fondée sur l'arbre syntaxique (acorn, I-5 de la revue) et non plus sur une expression
// régulière : chaînes, commentaires et gabarits ne sont jamais modifiés, et toutes les formes sont
// couvertes :
//   X.toString = Y          a.b.toString = Y          o["toString"] = Y
//   Object.assign(o, { toString: f })                 (affectation [[Set]] elle aussi)
// Chaque affectation `cible.nom = valeur` devient
//   __cartoucheOwn(cible, "nom").nom = valeur
// où `__cartoucheOwn` crée d'abord une propriété propre modifiable (puis l'affectation d'origine
// s'applique normalement). `Object.assign(o, src)` devient `__cartoucheAssign(o, src)`, qui fait de même
// pour les clés concernées. Les aides sont injectées une seule fois en tête du module réécrit.
//
// Le contrôle de non-régression du build n'est plus textuel : `scripts/check-frozen.mjs` évalue tous
// les chunks produits sous `Object.freeze(Object.prototype)`.
import { parse } from 'acorn';

export const PROTO_NAMES = [
  'toString',
  'valueOf',
  'toLocaleString',
  'hasOwnProperty',
  'isPrototypeOf',
  'propertyIsEnumerable',
  'constructor',
  '__defineGetter__',
  '__defineSetter__',
  '__lookupGetter__',
  '__lookupSetter__',
];
const NAMES = new Set(PROTO_NAMES);

const OWN = '__cartoucheOwn';
const ASSIGN = '__cartoucheAssign';
const HELPERS =
  `var ${OWN}=function(o,k){if(o!==null&&(typeof o==="object"||typeof o==="function")&&!Object.prototype.hasOwnProperty.call(o,k)&&Object.isExtensible(o))Object.defineProperty(o,k,{value:void 0,writable:!0,configurable:!0,enumerable:!0});return o};` +
  `var ${ASSIGN}=function(t){for(var i=1;i<arguments.length;i++){var s=arguments[i];if(s!=null)for(var k of ${JSON.stringify(PROTO_NAMES)})if(Object.prototype.hasOwnProperty.call(Object(s),k))${OWN}(t,k)}return Object.assign.apply(Object,arguments)};`;

function propName(m) {
  if (!m.computed && m.property.type === 'Identifier') return m.property.name;
  if (m.computed && m.property.type === 'Literal' && typeof m.property.value === 'string') return m.property.value;
  return null;
}

/** Parcours générique de l'arbre ESTree (sans dépendance supplémentaire). */
function walk(node, visit) {
  if (!node || typeof node.type !== 'string') return;
  visit(node);
  for (const k in node) {
    if (k === 'type' || k === 'start' || k === 'end' || k === 'loc' || k === 'range') continue;
    const v = node[k];
    if (Array.isArray(v)) for (const x of v) walk(x, visit);
    else if (v && typeof v === 'object' && typeof v.type === 'string') walk(v, visit);
  }
}

function parseModule(code) {
  for (const sourceType of ['module', 'script']) {
    try {
      return parse(code, { ecmaVersion: 'latest', sourceType, allowHashBang: true, allowAwaitOutsideFunction: true, allowReturnOutsideFunction: sourceType === 'script' });
    } catch {
      /* essai suivant */
    }
  }
  return null;
}

/** Sites concernés : `{ kind: 'assign', obj: [s, e] }` ou `{ kind: 'objectAssign', callee: [s, e] }`. */
function findSites(ast) {
  const sites = [];
  walk(ast, (n) => {
    if (n.type === 'AssignmentExpression' && n.left.type === 'MemberExpression' && !n.left.optional) {
      const name = propName(n.left);
      // `super.x = y` et les cibles déjà enveloppées sont ignorées.
      if (name && NAMES.has(name) && n.left.object.type !== 'Super') {
        const o = n.left.object;
        // Cible déjà enveloppée : `aide(cible, "nom").nom = ...` (l'aide peut avoir été renommée par le
        // minificateur ; on reconnaît la forme d'appel à deux arguments dont le second est le nom).
        const already =
          o.type === 'CallExpression' &&
          o.callee.type === 'Identifier' &&
          o.arguments.length === 2 &&
          ((o.arguments[1].type === 'Literal' && o.arguments[1].value === name) ||
            (o.arguments[1].type === 'TemplateLiteral' && o.arguments[1].expressions.length === 0 && o.arguments[1].quasis[0].value.cooked === name));
        if (!already) sites.push({ kind: 'assign', obj: [o.start, o.end], name });
      }
    } else if (
      n.type === 'CallExpression' &&
      n.callee.type === 'MemberExpression' &&
      !n.callee.computed &&
      n.callee.object.type === 'Identifier' &&
      n.callee.object.name === 'Object' &&
      n.callee.property.name === 'assign' &&
      // Sources (arguments après la cible) : un littéral sans clé concernée ni `...` est sûr.
      n.arguments
        .slice(1)
        .some((a) => a.type !== 'ObjectExpression' || a.properties.some((p) => p.type === 'SpreadElement' || (!p.computed && NAMES.has(p.key.name ?? p.key.value))))
    ) {
      sites.push({ kind: 'objectAssign', callee: [n.callee.start, n.callee.end] });
    }
  });
  return sites;
}

/** Réécrit les affectations sujettes à l'« override mistake ». Renvoie null si rien à faire. */
export function rewriteProtoAssignments(code) {
  if (!PROTO_NAMES.some((n) => code.includes(n)) && !code.includes('assign')) return null;
  const ast = parseModule(code);
  if (!ast) return null;
  const sites = findSites(ast);
  if (!sites.length) return null;
  // Remplacements de la fin vers le début (positions stables) ; les plages sont imbriquées ou disjointes.
  const edits = [];
  for (const s of sites) {
    if (s.kind === 'assign') {
      edits.push({ at: s.obj[0], text: `${OWN}(` });
      edits.push({ at: s.obj[1], text: `,${JSON.stringify(s.name)})` });
    } else {
      edits.push({ at: s.callee[0], del: s.callee[1] - s.callee[0], text: ASSIGN });
    }
  }
  edits.sort((a, b) => b.at - a.at || (a.del ? 1 : -1));
  let out = code;
  for (const e of edits) out = out.slice(0, e.at) + e.text + out.slice(e.at + (e.del ?? 0));
  // Aides en tête, après une éventuelle ligne `#!`.
  const shebang = out.startsWith('#!') ? out.indexOf('\n') + 1 : 0;
  return out.slice(0, shebang) + HELPERS + out.slice(shebang);
}

/** Nombre d'affectations restantes non protégées (diagnostic statique ; le contrôle qui fait foi est
 *  l'exécution sous prototype gelé de `scripts/check-frozen.mjs`). */
export function countProtoAssignments(code) {
  const ast = parseModule(code);
  return ast ? findSites(ast).length : 0;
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
