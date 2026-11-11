// SPDX-License-Identifier: GPL-3.0-or-later
// Backend simulé complet du contrat IPC (VITE_IPC_MOCK=1) : 65 commandes, 21 événements, 2 canaux.
// Il reproduit le comportement du cœur Rust décrit dans le cahier des charges, avec des délais
// réalistes, pour développer et tester le frontend sans Tauri.
import type { Backend, ChannelLike, Unlisten, WindowApi } from '../transport';
import type * as T from '../types';
import { COMMAND_NAMES } from '../commands';
import {
  BINARY_FILES, CHAT_REPLY, FIX_REPLY, INITIAL_FILES, INITIAL_PROVIDERS, MODELS, OLLAMA_PROVIDER_ID,
  PROJECT_DIR, PROJECT_NAME, RECIPES, SYNCTEX, TERMINAL_BANNER, demoLog, demoPdfUrl, remoteModelsFor, roleOf,
  type ProviderConfig,
} from './fixtures';
import { readScenario, type Scenario } from './scenarios';
import { DEFAULT_SETTINGS, PROJECT_KEYS, validateSetting } from './settingsDefaults';
import { buildOutline, detectRoot, includesOf, magicOf } from './texmeta';

type Listener = (payload: unknown) => void;

function hash(text: string): string {
  // FNV-1a 64 bits approché (deux moitiés 32 bits), suffisant pour la simulation.
  let h1 = 0x811c9dc5;
  let h2 = 0x01000193;
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    h1 = Math.imul(h1 ^ c, 0x01000193) >>> 0;
    h2 = Math.imul(h2 ^ c, 0x811c9dc5) >>> 0;
  }
  return h1.toString(16).padStart(8, '0') + h2.toString(16).padStart(8, '0');
}

const uuid = () =>
  typeof crypto !== 'undefined' && 'randomUUID' in crypto
    ? crypto.randomUUID()
    : Math.random().toString(16).slice(2) + Date.now().toString(16);

function err(code: T.ErrorCode, message: string, details: unknown = null): T.IpcError {
  return { code, message, details };
}

interface MockFile { text: string; hash: string; mtimeMs: number; eol: T.Eol; encoding: T.TextEncoding; }

interface PtyMock {
  session: T.PtySession;
  channel: ChannelLike<T.PtyData>;
  line: string;
  backlog: string;
  profile: string;
  running: boolean;
}

export function createMockBackend(scn: Scenario = readScenario()): Backend {
  const listeners = new Map<string, Set<Listener>>();
  const delay = (ms: number) => new Promise<void>((r) => setTimeout(r, ms / scn.speed));
  const emit = (event: string, payload: unknown) => {
    const set = listeners.get(event);
    if (!set) return;
    queueMicrotask(() => set.forEach((cb) => cb(structuredClone(payload))));
  };
  const enc = new TextEncoder();
  const store = (() => {
    try {
      return window.localStorage;
    } catch {
      return null;
    }
  })();
  const load = <V>(k: string, d: V): V => {
    try {
      const v = store?.getItem('cartouche-mock:' + k);
      return v ? (JSON.parse(v) as V) : d;
    } catch {
      return d;
    }
  };
  const save = (k: string, v: unknown) => {
    try {
      store?.setItem('cartouche-mock:' + k, JSON.stringify(v));
    } catch {
      /* stockage indisponible */
    }
  };

  // ------------------------------------------------------------------ état
  const firstRun = scn.has('firstRun');
  let userSettings: T.SettingsPatch = firstRun ? {} : load<T.SettingsPatch>('user', { 'onboarding.completed': true });
  let projectSettings: T.SettingsPatch = {};
  let keybindings: T.KeybindingsFile = load('keys', { version: 1, profile: 'texstudio', overrides: [] });
  let workspace: T.WorkspaceBlob | null = load<T.WorkspaceBlob | null>('workspace', null);

  const files = new Map<string, MockFile>();
  const resetFiles = () => {
    files.clear();
    const now = Date.now() - 3_600_000;
    for (const [rel, text0] of Object.entries(INITIAL_FILES)) {
      let text = text0;
      if (rel === 'sections/dimensionnement.tex' && scn.has('compileFailure')) {
        text = text.replace('  du constructeur.', '  du constructeur, marge de $30\\% soit \\qty{0.12}{N.m}.');
      }
      files.set(rel, { text, hash: hash(text), mtimeMs: now, eol: rel === 'rapport.tex' ? 'crlf' : 'lf', encoding: 'utf-8' });
    }
  };
  resetFiles();

  let projectOpen = false;
  let trust: T.TrustState = scn.has('untrusted') ? 'unknown' : 'trusted';
  let explicitRoot: string | null = null;
  let activeRel: string | null = null;
  const overlay = new Map<string, string>();
  let recent: T.RecentProject[] = [
    { path: PROJECT_DIR, name: PROJECT_NAME, openedAtMs: Date.now() - 3_600_000, singleFile: false, exists: true },
    { path: 'C:\\Users\\iker\\Documents\\tp-i2c', name: 'tp-i2c', openedAtMs: Date.now() - 86_400_000 * 2, singleFile: false, exists: true },
    { path: 'C:\\Users\\iker\\Documents\\salford\\mechatronics-c1', name: 'mechatronics-c1', openedAtMs: Date.now() - 86_400_000 * 6, singleFile: false, exists: true },
    { path: 'C:\\Users\\iker\\Desktop\\lettre-motivation.tex', name: 'lettre-motivation.tex', openedAtMs: Date.now() - 86_400_000 * 20, singleFile: true, exists: false },
  ];

  const effective = (): T.Settings => {
    const e = { ...DEFAULT_SETTINGS } as Record<string, unknown>;
    for (const [k, v] of Object.entries(userSettings)) if (v !== null && v !== undefined) e[k] = v;
    for (const [k, v] of Object.entries(projectSettings)) if (v !== null && v !== undefined) e[k] = v;
    return e as unknown as T.Settings;
  };
  const snapshot = (): T.SettingsSnapshot => ({
    effective: effective(), defaults: { ...DEFAULT_SETTINGS }, user: { ...userSettings },
    project: projectOpen ? { ...projectSettings } : null,
  });

  const texFiles = () => [...files.keys()].filter((r) => r.endsWith('.tex'));
  const textOf = (rel: string) => overlay.get(rel) ?? files.get(rel)?.text ?? '';
  const rootInfo = (): T.RootInfo => {
    const all: Record<string, string> = {};
    for (const r of files.keys()) all[r] = textOf(r);
    const det = detectRoot(all, activeRel, explicitRoot);
    const magic = det.rootRel ? magicOf(textOf(activeRel ?? det.rootRel)) : magicOf('');
    let recipe: T.RecipeId = effective()['compile.recipe'];
    let recipeFromMagic = false;
    if (magic.program === 'xelatex') { recipe = 'latexmkXe'; recipeFromMagic = true; }
    else if (magic.program === 'lualatex') { recipe = 'latexmkLua'; recipeFromMagic = true; }
    else if (magic.program === 'pdflatex') { recipe = 'latexmkPdf'; recipeFromMagic = true; }
    return {
      rootRel: det.rootRel, reason: det.reason, candidates: det.candidates, magic, recipe, recipeFromMagic,
      includes: det.rootRel ? includesOf(all, det.rootRel) : [],
    };
  };
  const projectInfo = (): T.ProjectInfo => ({
    rootDir: PROJECT_DIR, name: PROJECT_NAME, singleFile: false, trust,
    trustReasons: trust === 'trusted' ? [] : ['latexmkrc'], root: rootInfo(), hasTexFiles: texFiles().length > 0,
    outDir: '.build', pdfUpToDate: !scn.has('compileFailure'),
  });
  const outline = (): T.Outline => {
    const all: Record<string, string> = {};
    for (const r of files.keys()) all[r] = textOf(r);
    const root = rootInfo().rootRel;
    return { rootRel: root, nodes: root ? buildOutline(all, root) : [], generatedAtMs: Date.now() };
  };
  let outlineTimer: ReturnType<typeof setTimeout> | null = null;
  const scheduleOutline = () => {
    if (outlineTimer) clearTimeout(outlineTimer);
    outlineTimer = setTimeout(() => emit('project://outline', outline()), 300 / scn.speed);
  };
  const fsEntry = (rel: string): T.FsEntry => {
    const f = files.get(rel);
    const b = BINARY_FILES.find((x) => x.rel === rel);
    return {
      rel, kind: 'file', sizeBytes: f ? enc.encode(f.text).length : (b?.sizeBytes ?? 0), mtimeMs: f?.mtimeMs ?? Date.now(),
      role: b?.role ?? roleOf(rel), excluded: rel.startsWith('.build/') || rel.endsWith('.aux'),
    };
  };
  const listFiles = (): T.FileTreeSnapshot => {
    const rels = [...files.keys(), ...BINARY_FILES.map((b) => b.rel)];
    const dirs = new Set<string>();
    for (const r of rels) {
      const parts = r.split('/');
      for (let i = 1; i < parts.length; i++) dirs.add(parts.slice(0, i).join('/'));
    }
    const entries: T.FsEntry[] = [
      ...[...dirs].map((d) => ({ rel: d, kind: 'dir' as const, sizeBytes: 0, mtimeMs: Date.now(), role: 'other' as const, excluded: d === '.build' })),
      ...rels.map(fsEntry),
    ];
    return { entries, truncated: false };
  };

  // ------------------------------------------------------------------ compilation
  interface Job { started: T.CompileStartedEvent; cancelled: boolean; timers: ReturnType<typeof setTimeout>[]; }
  let running: Job | null = null;
  let queued: { kind: T.CompileKind; trigger: T.CompileTrigger; jobId: string } | null = null;
  let last: T.CompileResult | null = null;
  let lastSuccessPdf: T.PdfDocumentRef | null = scn.has('noTex') || scn.has('welcome')
    ? null
    : { buildId: 'initial', url: demoPdfUrl + '#initial', pdfAbs: PROJECT_DIR + '\\.build\\rapport.pdf', sizeBytes: 188067, mtimeMs: Date.now() - 3_600_000, stale: false };
  let currentBuild = lastSuccessPdf?.buildId ?? null;
  let previousBuild: string | null = null;
  let lastLog = demoLog;
  const synctexMs: number[] = [];

  const knownLabels = () => {
    const s = new Set<string>();
    for (const r of texFiles()) for (const m of textOf(r).matchAll(/\\label\{([^}]+)\}/g)) s.add(m[1]);
    return s;
  };

  function diagnose(): T.Diagnostic[] {
    const out: T.Diagnostic[] = [];
    const labels = knownLabels();
    let logLine = 400;
    const root = rootInfo();
    const fileSet = root.rootRel ? [root.rootRel, ...root.includes] : texFiles();
    for (const rel of fileSet) {
      const lines = textOf(rel).split('\n');
      lines.forEach((ln, i) => {
        const line = i + 1;
        const code = ln.replace(/(^|[^\\])%.*$/, '$1');
        const loc: T.FileLoc = { rel, abs: PROJECT_DIR + '\\' + rel.replaceAll('/', '\\') };
        const um = code.match(/\\(undefined\w*|textbff|sectoin|beign)\b/);
        if (um) {
          out.push({
            id: uuid(), severity: 'error', code: 'undefinedControlSequence', file: loc, line, endLine: null,
            message: 'Undefined control sequence.', detail: `l.${line} ${code.trim().slice(0, 60)}`,
            command: '\\' + um[1], package: null, logLine: logLine++,
            raw: `./${rel}:${line}: Undefined control sequence.\nl.${line} ${code.trim()}`, source: 'latex',
          });
        }
        const dollars = (code.replace(/\\\$/g, '').match(/\$/g) ?? []).length;
        if (dollars % 2 === 1 && !/\\begin\{(equation|align)/.test(code)) {
          out.push({
            id: uuid(), severity: 'error', code: 'missingDollar', file: loc, line, endLine: null,
            message: 'Missing $ inserted.', detail: `<inserted text> $\nl.${line} ${code.trim().slice(0, 60)}`,
            command: null, package: null, logLine: logLine++,
            raw: `./${rel}:${line}: Missing $ inserted.\n<inserted text> $\nl.${line} ${code.trim()}`, source: 'latex',
          });
        }
        for (const m of code.matchAll(/\\(?:c|C|eq|auto)?ref\{([^}]+)\}/g)) {
          for (const lab of m[1].split(',')) {
            if (!labels.has(lab.trim())) {
              out.push({
                id: uuid(), severity: 'warning', code: 'undefinedReference', file: loc, line, endLine: null,
                message: `Reference \`${lab.trim()}' on page 5 undefined on input line ${line}.`, detail: null,
                command: null, package: null, logLine: logLine++,
                raw: `LaTeX Warning: Reference \`${lab.trim()}' on page 5 undefined on input line ${line}.`, source: 'latex',
              });
            }
          }
        }
        if (/TODO/.test(ln) && false) out.push();
      });
    }
    // Bad box réelle du journal de démonstration
    out.push({
      id: uuid(), severity: 'badbox', code: 'overfullHbox',
      file: { rel: 'sections/introduction.tex', abs: PROJECT_DIR + '\\sections\\introduction.tex' }, line: 5, endLine: 8,
      message: 'Overfull \\hbox (4.00737pt too wide) in paragraph at lines 5--8', detail: null, command: null,
      package: null, logLine: 995, raw: 'Overfull \\hbox (4.00737pt too wide) in paragraph at lines 5--8', source: 'latex',
    });
    return out.sort((a, b) => (a.file?.rel ?? '').localeCompare(b.file?.rel ?? '') || (a.line ?? 0) - (b.line ?? 0));
  }

  function startJob(kind: T.CompileKind, trigger: T.CompileTrigger, jobId: string) {
    const ri = rootInfo();
    const recipe = ri.recipe;
    const started: T.CompileStartedEvent = {
      jobId, kind, trigger, recipe, rootRel: ri.rootRel ?? 'rapport.tex',
      commandLine: RECIPES.find((r) => r.id === recipe)?.commandPreview ?? 'latexmk', startedAtMs: Date.now(),
    };
    const job: Job = { started, cancelled: false, timers: [] };
    running = job;
    emit('compile://started', started);
    const at = (ms: number, fn: () => void) => job.timers.push(setTimeout(() => !job.cancelled && fn(), ms / scn.speed));
    const lines = demoLog.split('\n');
    const total = scn.has('miktexInstall') ? 2600 : 1400;
    if (scn.has('compileStalled')) {
      at(400, () => emit('compile://progress', { jobId, phase: 'latex', pass: 1, elapsedMs: 400, lastLine: '(./rapport.tex', installingPackage: null }));
      at(3000, () => finish(job, 'stalled'));
      return;
    }
    at(120, () => emit('compile://progress', { jobId, phase: 'latex', pass: 1, elapsedMs: 120, lastLine: lines[0], installingPackage: null }));
    for (let i = 0; i < 6; i++) {
      const chunk = lines.slice(Math.floor((i * lines.length) / 6), Math.floor(((i + 1) * lines.length) / 6)).join('\n') + '\n';
      at(150 + i * 160, () => emit('compile://output', { jobId, stream: 'stdout', chunk }));
    }
    if (scn.has('miktexInstall')) {
      at(500, () => {
        emit('compile://package-install', { jobId, package: 'siunitx', state: 'installing' });
        emit('app://notify', { id: 'miktex-siunitx', level: 'info', source: 'tex', message: 'MiKTeX installe siunitx...', detail: null, actions: [], sticky: false, progress: null });
      });
      at(1700, () => {
        emit('compile://package-install', { jobId, package: 'siunitx', state: 'installed' });
        emit('app://notify', { id: 'miktex-siunitx', level: 'success', source: 'tex', message: 'siunitx installé.', detail: null, actions: [], sticky: false, progress: null });
      });
    }
    at(total * 0.6, () => emit('compile://progress', { jobId, phase: 'latex', pass: 2, elapsedMs: total * 0.6, lastLine: 'Output written on .build/rapport.pdf', installingPackage: null }));
    at(total, () => finish(job, 'auto'));
  }

  function finish(job: Job, mode: 'auto' | 'cancelled' | 'stalled') {
    job.timers.forEach(clearTimeout);
    const now = Date.now();
    const s = job.started;
    let status: T.CompileStatusKind;
    let diags: T.Diagnostic[] = [];
    let pdf: T.PdfDocumentRef | null = null;
    let message: string | null = null;
    if (mode === 'cancelled') { status = 'cancelled'; message = 'Compilation annulée.'; }
    else if (mode === 'stalled') {
      status = 'stalled';
      message = 'latexmk attend une entrée (fichier manquant ?). Compilation arrêtée après 30 s sans sortie.';
    } else if (scn.has('noTex')) {
      status = 'spawnError';
      message = 'Aucune distribution TeX trouvée. Installez MiKTeX ou TeX Live, ou utilisez Tectonic.';
    } else {
      diags = s.kind === 'build' ? diagnose() : [];
      const errors = diags.filter((d) => d.severity === 'error').length;
      status = errors ? 'failure' : 'success';
      if (!errors) {
        const buildId = uuid();
        pdf = { buildId, url: demoPdfUrl + '#' + buildId, pdfAbs: PROJECT_DIR + '\\.build\\rapport.pdf', sizeBytes: 188067, mtimeMs: now, stale: false };
        previousBuild = currentBuild;
        currentBuild = buildId;
        lastSuccessPdf = pdf;
      }
      lastLog = demoLog + (errors ? diags.filter((d) => d.severity === 'error').map((d) => '\n' + d.raw).join('') + '\n! Emergency stop.\n' : '');
    }
    const counts: T.DiagnosticCounts = {
      errors: diags.filter((d) => d.severity === 'error').length, warnings: diags.filter((d) => d.severity === 'warning').length,
      badBoxes: diags.filter((d) => d.severity === 'badbox').length, infos: diags.filter((d) => d.severity === 'info').length,
    };
    last = {
      jobId: s.jobId, kind: s.kind, trigger: s.trigger, recipe: s.recipe, rootRel: s.rootRel, status,
      exitCode: status === 'success' ? 0 : status === 'cancelled' ? null : 1, durationMs: now - s.startedAtMs, finishedAtMs: now,
      diagnostics: diags, counts, pdf, synctex: !!pdf, logAbs: PROJECT_DIR + '\\.build\\rapport.log', message,
    };
    running = null;
    emit('compile://finished', last);
    if (queued) {
      const q = queued;
      queued = null;
      setTimeout(() => startJob(q.kind, q.trigger, q.jobId), 10);
    }
  }

  let quietTimer: ReturnType<typeof setTimeout> | null = null;
  function externalCompile() {
    const mode = effective()['compile.autoMode'];
    if (mode === 'off') return;
    if (quietTimer) clearTimeout(quietTimer);
    quietTimer = setTimeout(() => {
      quietTimer = null;
      const jobId = uuid();
      if (running) queued = { kind: 'build', trigger: 'external', jobId };
      else startJob('build', 'external', jobId);
    }, effective()['compile.externalQuietMs'] / scn.speed);
  }

  /** Simule l'écriture d'un agent CLI (Claude Code) dans un fichier du projet. */
  function agentWrite(rel = 'sections/dimensionnement.tex') {
    const f = files.get(rel);
    if (!f) return;
    let text = f.text;
    if (text.includes('$\\eta = \\num{0.9}$')) text = text.replace('$\\eta = \\num{0.9}$', '$\\eta = \\num{0.92}$');
    else text = text.replace('\\qty{1.2}{A}', '\\qty{1.25}{A}');
    text = text.replace('du constructeur.', 'du constructeur (fiche 17HS8401).');
    const nf: MockFile = { ...f, text, hash: hash(text), mtimeMs: Date.now() };
    files.set(rel, nf);
    emit('fs://changed', { changes: [{ rel, kind: 'modified', fromRel: null, entryKind: 'file', external: true, hash: nf.hash, mtimeMs: nf.mtimeMs }] });
    scheduleOutline();
    externalCompile();
  }

  // ------------------------------------------------------------------ PTY
  const ptys = new Map<string, PtyMock>();
  const profiles = (): T.TerminalProfile[] => {
    const model = effective()['ai.chatModel'] ?? 'qwen3.5:9b';
    const base: T.TerminalProfile[] = [
      { id: 'powershell', label: 'PowerShell', command: 'pwsh.exe', args: ['-NoLogo', '-NoExit', '-Command', '[Console]::OutputEncoding=[Console]::InputEncoding=[Text.UTF8Encoding]::new($false)'], env: {}, cwd: 'projectDir', submenu: [], builtin: true, available: true, resolvedExe: 'C:\\Program Files\\PowerShell\\7\\pwsh.exe', unavailableReason: null },
      { id: 'cmd', label: 'cmd', command: 'cmd.exe', args: ['/K', 'chcp 65001 >NUL'], env: {}, cwd: 'projectDir', submenu: [], builtin: true, available: true, resolvedExe: 'C:\\Windows\\System32\\cmd.exe', unavailableReason: null },
      { id: 'ollama', label: 'Ollama', command: 'pwsh.exe', args: ['-NoExit', '-Command', 'ollama ps'], env: {}, cwd: 'projectDir', submenu: [
        { label: 'ollama serve', args: ['-NoExit', '-Command', 'ollama serve'] },
        { label: `ollama run ${model}`, args: ['-NoExit', '-Command', `ollama run ${model}`] },
        { label: `ollama launch claude --model ${model}`, args: ['-NoExit', '-Command', `ollama launch claude --model ${model}`] },
      ], builtin: true, available: !scn.has('ollamaNotInstalled'), resolvedExe: 'C:\\Users\\iker\\AppData\\Local\\Programs\\Ollama\\ollama.exe', unavailableReason: scn.has('ollamaNotInstalled') ? 'ollama introuvable dans le PATH, voir Réglages > Agents' : null },
      { id: 'claude', label: 'Claude Code', command: 'claude', args: [], env: {}, cwd: 'projectDir', submenu: [], builtin: true, available: true, resolvedExe: 'C:\\Users\\iker\\.local\\bin\\claude.exe', unavailableReason: null },
      { id: 'codex', label: 'Codex', command: 'codex', args: [], env: {}, cwd: 'projectDir', submenu: [], builtin: true, available: false, resolvedExe: null, unavailableReason: 'codex introuvable dans le PATH, voir Réglages > Agents' },
    ];
    return base;
  };
  const prompt = (p: PtyMock) =>
    p.profile === 'cmd' ? `${PROJECT_DIR}>` : p.profile === 'claude' ? '\x1b[1m>\x1b[0m ' : `\x1b[90mPS ${PROJECT_DIR}>\x1b[0m `;
  const ptyOut = (p: PtyMock, s: string) => {
    p.backlog = (p.backlog + s).slice(-262_144);
    const buf = enc.encode(s);
    p.channel.onmessage(buf.buffer.slice(buf.byteOffset, buf.byteOffset + buf.byteLength) as ArrayBuffer);
  };
  function runLine(p: PtyMock, cmd: string) {
    const c = cmd.trim();
    if (p.profile === 'claude') {
      if (!c) return ptyOut(p, prompt(p));
      const steps = [
        `\x1b[32m●\x1b[0m \x1b[1mRead\x1b[0m(sections/dimensionnement.tex)\r\n  \x1b[2m⎿  Read 64 lines\x1b[0m\r\n`,
        `\x1b[32m●\x1b[0m \x1b[1mUpdate\x1b[0m(sections/dimensionnement.tex)\r\n  \x1b[2m⎿  Updated sections/dimensionnement.tex with 1 addition and 1 removal\x1b[0m\r\n`,
        `\x1b[32m●\x1b[0m C'est fait. La modification est enregistrée ; Cartouche recompile après la période de calme.\r\n\r\n`,
      ];
      p.running = true;
      steps.forEach((s, i) => setTimeout(() => {
        ptyOut(p, s);
        if (i === 1) agentWrite();
        if (i === steps.length - 1) { p.running = false; ptyOut(p, prompt(p)); }
      }, (400 + i * 600) / scn.speed));
      return;
    }
    const [head, ...rest] = c.split(/\s+/);
    switch ((head ?? '').toLowerCase()) {
      case '': break;
      case 'ls': case 'dir': case 'get-childitem':
        ptyOut(p, '\r\n' + [...new Set([...files.keys(), ...BINARY_FILES.map((b) => b.rel)].map((r) => r.split('/')[0]))].join('\r\n') + '\r\n');
        break;
      case 'echo': case 'write-output': ptyOut(p, rest.join(' ').replace(/^"|"$/g, '') + '\r\n'); break;
      case 'cls': case 'clear': ptyOut(p, '\x1b[2J\x1b[H'); break;
      case 'agent': ptyOut(p, 'Écriture simulée dans sections/dimensionnement.tex\r\n'); agentWrite(); break;
      case 'latexmk': ptyOut(p, 'Latexmk: All targets (.build/rapport.pdf) are up-to-date\r\n'); break;
      case 'exit':
        ptys.delete(p.session.sessionId);
        emit('pty://exit', { sessionId: p.session.sessionId, exitCode: 0 });
        return;
      case 'colors':
        for (let i = 0; i < 16; i++) ptyOut(p, `\x1b[${i < 8 ? 30 + i : 82 + i}m■ ${i}\x1b[0m `);
        ptyOut(p, '\r\n\x1b[38;2;79;179;196mtruecolor 24 bits\x1b[0m\r\n');
        break;
      default:
        ptyOut(p, `${head} : terme non reconnu (terminal simulé). Essayez ls, echo, agent, colors, exit.\r\n`);
    }
    ptyOut(p, prompt(p));
  }

  // ------------------------------------------------------------------ Ollama
  let ollamaState: T.OllamaState = scn.has('ollamaNotInstalled') ? 'notInstalled' : scn.has('ollamaOffline') ? 'offline' : 'online';
  const loaded = new Set<string>(['qwen3.5:9b']);
  const ollamaStatusObj = (): T.OllamaStatus => ({
    state: ollamaState, host: effective()['ai.ollamaHost'], version: ollamaState === 'notInstalled' ? null : '0.40.1',
    binaryPath: ollamaState === 'notInstalled' ? null : 'C:\\Users\\iker\\AppData\\Local\\Programs\\Ollama\\ollama.exe',
    loaded: ollamaState === 'online' ? [...loaded].map((name) => ({ name, sizeBytes: MODELS.find((m) => m.name === name)?.sizeBytes ?? 0, sizeVramBytes: 5_400_000_000, expiresAtMs: Date.now() + 600_000 })) : [],
    checkedAtMs: Date.now(),
  });
  const models = () => (scn.has('noModel') ? MODELS.filter((m) => !m.roles.includes('chat')) : MODELS).map((m) => ({ ...m, loaded: loaded.has(m.name) }));
  const chatReqs = new Map<string, { cancelled: boolean; timer?: ReturnType<typeof setTimeout> }>();
  const pulls = new Map<string, { cancelled: boolean }>();
  const conversations = new Map<string, T.Conversation>();

  // ------------------------------------------------------------------ fournisseurs d'IA (Palier 1b)
  // Configuration persistée (jamais de clé API) ; les clés sont réduites à un booléen hasKey tenu
  // en mémoire pour la session, comme le cœur n'expose jamais la clé en clair.
  const providerConfigs: ProviderConfig[] = load<ProviderConfig[]>('providers', INITIAL_PROVIDERS).map((p) => ({ ...p }));
  const providerKeys = new Set<string>(); // ids ayant une clé enregistrée
  const isRemoteKind = (k: T.ProviderKind) => k !== 'ollama';
  const saveProviders = () => save('providers', providerConfigs);
  const providerInfo = (p: ProviderConfig): T.ProviderInfo => ({
    id: p.id, kind: p.kind, label: p.label, baseUrl: p.baseUrl, enabled: p.enabled,
    defaultModel: p.defaultModel, isRemote: isRemoteKind(p.kind), hasKey: providerKeys.has(p.id),
  });
  const findProvider = (id: string) => providerConfigs.find((p) => p.id === id);

  // ------------------------------------------------------------------ base de connaissances (Palier 2)
  const kbDocs: { sourceKind: string; sourcePath: string; title: string; content: string; meta: [string, string][] }[] = [
    { sourceKind: 'cwl', sourcePath: 'cwl/tikz.cwl', title: 'tikz', content: '\\begin{tikzpicture}\n\\draw\n\\node\n', meta: [['package', 'tikz']] },
    { sourceKind: 'cwl', sourcePath: 'cwl/graphicx.cwl', title: 'graphicx', content: '\\includegraphics[#1]{#2}\n', meta: [['package', 'graphicx']] },
    { sourceKind: 'sty', sourcePath: 'iker.sty', title: 'iker', content: '% iker.sty v1.0\n\\ProvidesPackage{iker}\n\\usepackage{tikz}\n', meta: [['kind', 'user-style']] },
    { sourceKind: 'dependency', sourcePath: 'deps/tokio.md', title: 'tokio', content: 'Runtime async multithreadé. Choix principal pour tout ce qui est I/O.', meta: [['name', 'tokio'], ['license', 'MIT'], ['decision', 'retenu']] },
    { sourceKind: 'dependency', sourcePath: 'deps/rusqlite.md', title: 'rusqlite', content: 'Binding SQLite complet (bundled), supporte FTS5.', meta: [['name', 'rusqlite'], ['license', 'MIT'], ['decision', 'retenu']] },
  ];

  /** Flux de chat simulé pour un fournisseur distant (ai_chat_start avec providerId distant). */
  function remoteChat(prov: ProviderConfig, req: T.ChatStartReq, onEvent: ChannelLike<T.ChatStreamEvent>): { requestId: string } {
    if (!prov.enabled) throw err('unavailable', `Fournisseur « ${prov.label} » désactivé.`);
    if (!providerKeys.has(prov.id)) throw err('restricted', 'Clé API requise pour envoyer une requête à ce fournisseur.');
    if (scn.has('providerUnreachable')) throw err('network', `Hôte injoignable : ${prov.baseUrl.replace(/^https?:\/\//, '')} ne répond pas.`);
    const known = remoteModelsFor(prov.kind);
    if (req.model && !known.some((m) => m.name === req.model)) throw err('modelNotFound', `Modèle introuvable chez ce fournisseur : ${req.model}`);
    const requestId = uuid();
    const st: { cancelled: boolean; timer?: ReturnType<typeof setTimeout> } = { cancelled: false };
    chatReqs.set(requestId, st);
    const t0 = performance.now();
    const promptChars = req.messages.reduce((n, m) => n + m.content.length, 0);
    const ctxTokens = Math.ceil(promptChars / 3.5);
    const reply = `Réponse simulée du fournisseur distant « ${prov.label} » (${req.model}). En production, cette requête part vers ${prov.baseUrl} ; ici elle reste locale.\n\n${CHAT_REPLY}`;
    const chunks = reply.match(/[\s\S]{1,14}/g) ?? [];
    let i = 0;
    const step = () => {
      if (st.cancelled) return;
      if (i < chunks.length) {
        onEvent.onmessage({ type: 'delta', content: chunks[i++], thinking: null });
        st.timer = setTimeout(step, 24 / scn.speed);
      } else {
        const total = performance.now() - t0;
        onEvent.onmessage({ type: 'done', stats: { promptTokens: ctxTokens, evalTokens: Math.ceil(reply.length / 3.5), loadMs: 0, promptEvalMs: 180, evalMs: total - 200, totalMs: total, firstTokenMs: 420, tokensPerSecond: 44.1 }, doneReason: 'stop' });
        chatReqs.delete(requestId);
      }
    };
    st.timer = setTimeout(step, 320 / scn.speed);
    (st as unknown as { channel: ChannelLike<T.ChatStreamEvent> }).channel = onEvent;
    return { requestId };
  }

  // ------------------------------------------------------------------ commandes
  const requireProject = () => { if (!projectOpen) throw err('noProject', 'Aucun projet ouvert.'); };

  const handlers: Record<string, (args: any) => unknown | Promise<unknown>> = {
    async app_bootstrap() {
      await delay(20);
      const openRequest = scn.has('welcome') || firstRun ? [] : [PROJECT_DIR];
      return {
        app: { version: '0.1.0', ipcVersion: 1, platform: 'windows', arch: 'x86_64', configDir: 'C:\\Users\\iker\\AppData\\Roaming\\fr.cartouche.app', dataDir: 'C:\\Users\\iker\\AppData\\Local\\fr.cartouche.app', logDir: 'C:\\Users\\iker\\AppData\\Local\\fr.cartouche.app\\logs', debug: true, webviewVersion: '142.0.3595.53' },
        settings: snapshot(), keybindings, recent, firstRun: !effective()['onboarding.completed'], openRequest,
        processStartAtMs: performance.timeOrigin,
      } satisfies T.Bootstrap;
    },
    app_metrics_report: ({ req }: { req: T.MetricsReport }) => { metricMarks.push(...req.marks); },
    app_metrics_get: (): T.MetricsSnapshot => ({
      processStartAtMs: performance.timeOrigin, marks: metricMarks,
      compile: { lastDurationMs: last?.durationMs ?? null, lastOverheadMs: 42, count: last ? 1 : 0 },
      synctex: { medianForwardMs: median(synctexMs), medianInverseMs: median(synctexMs), backend: 'native' },
      ai: { lastFirstTokenMs: 310, lastTokensPerSecond: 38 },
      memory: { coreRssBytes: 38_000_000, webviewRssBytes: 121_000_000, ptyCount: ptys.size },
    }),
    app_notify_action: () => undefined,
    sys_keyboard_layout: (): T.KeyboardLayoutInfo => ({ klid: '0000040C', family: 'azertyFr' }),
    sys_hardware: (): T.HardwareInfo => hardware,
    async env_detect({ req }: { req: { force: boolean } }) {
      const items = envItems();
      // Comme le cœur (env-cache.json), un appel non forcé hors premier lancement répond depuis le cache.
      if (!req.force && !firstRun) return { items, tex: texDist(), hardware, detectedAtMs: Date.now() } satisfies T.EnvReport;
      for (const it of items) emit('env://item', { ...it, state: 'checking', version: null, detail: null, actions: [] });
      for (const it of items) { await delay(180 + Math.random() * 260); emit('env://item', it); }
      return { items, tex: texDist(), hardware, detectedAtMs: Date.now() } satisfies T.EnvReport;
    },
    async tectonic_download() {
      const total = 21_000_000;
      for (let r = 0; r <= total; r += 2_100_000) { await delay(200); emit('tectonic://progress', { receivedBytes: r, totalBytes: total }); }
      return { path: 'C:\\Users\\iker\\AppData\\Local\\fr.cartouche.app\\tools\\tectonic\\tectonic.exe', version: '0.17.2' };
    },
    tectonic_download_cancel: () => false,
    tex_miktex_set_autoinstall: () => texDist(),
    settings_get: () => snapshot(),
    settings_set({ req }: { req: { scope: T.SettingsScope; patch: T.SettingsPatch } }) {
      if (req.scope === 'project') {
        requireProject();
        for (const k of Object.keys(req.patch)) if (!PROJECT_KEYS(k)) throw err('invalidArgument', `La clé ${k} n'est pas autorisée au niveau projet.`, { key: k });
      }
      for (const [k, v] of Object.entries(req.patch)) {
        if (v === null) continue;
        const problem = validateSetting(k, v);
        if (problem) throw err('invalidArgument', problem, { key: k });
      }
      const target = req.scope === 'user' ? { ...userSettings } : { ...projectSettings };
      for (const [k, v] of Object.entries(req.patch)) {
        if (v === null) delete (target as Record<string, unknown>)[k];
        else (target as Record<string, unknown>)[k] = v;
      }
      if (req.scope === 'user') { userSettings = target; save('user', userSettings); } else projectSettings = target;
      const snap = snapshot();
      emit('settings://changed', snap);
      return snap;
    },
    keybindings_get: () => keybindings,
    keybindings_set: ({ req }: { req: T.KeybindingsFile }) => { keybindings = req; save('keys', req); },
    // Le cœur ouvre le dialogue (M-1) : le mock simule un fichier choisi, sans chemin venant du webview.
    keybindings_import: (): T.KeybindingsFile | null => keybindings,
    keybindings_export: (): T.AbsPath | null => 'C:\\Users\\iker\\keybindings.json',
    workspace_get: () => { requireProject(); return workspace; },
    workspace_set: ({ req }: { req: T.WorkspaceBlob }) => {
      requireProject();
      if (JSON.stringify(req).length > 1_048_576) throw err('tooLarge', 'État d\'espace de travail supérieur à 1 Mio.');
      workspace = req; save('workspace', req);
    },
    async project_open({ req }: { req: { path: string } }) {
      await delay(60);
      if (!req.path.startsWith(PROJECT_DIR)) {
        if (recent.find((r) => r.path === req.path && !r.exists)) throw err('notFound', `Dossier introuvable : ${req.path}`);
      }
      projectOpen = true;
      activeRel = null;
      recent = [{ ...recent[0], openedAtMs: Date.now() }, ...recent.slice(1)];
      if (scn.has('agentWrites')) setTimeout(() => agentWrite(), 6000 / scn.speed);
      setTimeout(() => emit('project://outline', outline()), 120 / scn.speed);
      return projectInfo();
    },
    project_close: () => { projectOpen = false; overlay.clear(); },
    project_recent_list: () => recent,
    project_recent_remove: ({ req }: { req: { path: string } }) => (recent = recent.filter((r) => r.path !== req.path)),
    project_set_trust: ({ req }: { req: { trusted: boolean } }) => {
      requireProject(); trust = req.trusted ? 'trusted' : 'restricted';
      const pi = projectInfo(); emit('project://trust-changed', pi); return pi;
    },
    project_set_root: ({ req }: { req: { rel: string | null } }) => {
      requireProject();
      if (req.rel && !files.has(req.rel)) throw err('notFound', `Fichier introuvable : ${req.rel}`);
      if (req.rel && !req.rel.endsWith('.tex')) throw err('invalidArgument', 'La racine doit être un fichier .tex.');
      explicitRoot = req.rel;
      const ri = rootInfo(); emit('project://root-changed', ri); scheduleOutline(); return ri;
    },
    project_set_active_file: ({ req }: { req: { rel: string | null } }) => { requireProject(); activeRel = req.rel; return rootInfo(); },
    project_list_files: () => { requireProject(); return listFiles(); },
    project_get_outline: () => { requireProject(); return outline(); },
    editor_state_report: ({ req }: { req: T.EditorStateReport }) => {
      requireProject();
      const open = new Set(req.buffers.map((b) => b.rel));
      for (const k of [...overlay.keys()]) if (!open.has(k)) overlay.delete(k);
      for (const b of req.buffers) {
        if (!b.dirty) overlay.delete(b.rel);
        else if (b.text !== null) overlay.set(b.rel, b.text);
      }
      scheduleOutline();
    },
    search_start: ({ req }: { req: T.SearchReq }) => {
      requireProject();
      let re: RegExp;
      try {
        const src = req.isRegex ? req.query : req.query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
        re = new RegExp(req.wholeWord ? `\\b${src}\\b` : src, req.caseSensitive ? 'g' : 'gi');
      } catch (e) {
        throw err('invalidArgument', `Expression régulière invalide : ${(e as Error).message}`);
      }
      const jobId = uuid();
      const t0 = performance.now();
      setTimeout(() => {
        let total = 0; let nf = 0;
        const rels = req.scope === 'openFiles' ? req.openRels : [...files.keys()];
        for (const rel of rels) {
          const lines = textOf(rel).split('\n');
          const matches: T.SearchMatch[] = [];
          lines.forEach((ln, i) => {
            for (const m of ln.matchAll(re)) {
              if (!m[0]) continue;
              const start = Math.max(0, (m.index ?? 0) - 60);
              matches.push({ line: i + 1, column: m.index ?? 0, length: m[0].length, preview: ln.slice(start, start + 200), previewColumn: (m.index ?? 0) - start });
            }
          });
          if (matches.length) { nf++; total += matches.length; emit('search://results', { jobId, rel, matches: matches.slice(0, req.maxResults) }); }
        }
        emit('search://done', { jobId, totalMatches: total, totalFiles: nf, truncated: false, durationMs: Math.round(performance.now() - t0), error: null });
      }, 40 / scn.speed);
      return { jobId };
    },
    search_cancel: () => undefined,
    search_replace: ({ req }: { req: T.ReplaceReq }) => {
      let n = 0; let changed = 0;
      const src = req.search.isRegex ? req.search.query : req.search.query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
      const re = new RegExp(src, req.search.caseSensitive ? 'g' : 'gi');
      for (const rel of req.rels) {
        const f = files.get(rel); if (!f) continue;
        const text = f.text.replace(re, () => { n++; return req.replacement; });
        if (text !== f.text) { changed++; files.set(rel, { ...f, text, hash: hash(text), mtimeMs: Date.now() }); }
      }
      return { filesChanged: changed, replacements: n, failed: [] };
    },
    async fs_read_file({ req }: { req: { rel: string } }) {
      requireProject();
      await delay(8);
      if (req.rel.includes('..')) throw err('outsideProject', 'Chemin hors du projet.');
      const f = files.get(req.rel);
      if (!f) {
        if (BINARY_FILES.some((b) => b.rel === req.rel)) throw err('binary', 'Fichier binaire : ouverture impossible dans l\'éditeur.');
        throw err('notFound', `Fichier introuvable : ${req.rel}`);
      }
      return { rel: req.rel, text: f.text, encoding: f.encoding, eol: f.eol, mixedEol: false, hash: f.hash, mtimeMs: f.mtimeMs, sizeBytes: enc.encode(f.text).length, readOnly: false } satisfies T.FileContent;
    },
    async fs_write_file({ req }: { req: T.WriteFileReq }) {
      requireProject();
      await delay(10);
      const f = files.get(req.rel);
      if (!f && !req.create) throw err('notFound', `Fichier introuvable : ${req.rel}`);
      if (f && req.expectedHash && req.expectedHash !== f.hash && !req.force) {
        throw err('conflict', `${req.rel} a été modifié sur le disque.`, { diskHash: f.hash, diskMtimeMs: f.mtimeMs });
      }
      const h = hash(req.text);
      const nf: MockFile = { text: req.text, hash: h, mtimeMs: Date.now(), eol: req.eol, encoding: req.encoding };
      files.set(req.rel, nf);
      overlay.delete(req.rel);
      setTimeout(() => emit('fs://changed', { changes: [{ rel: req.rel, kind: f ? 'modified' : 'created', fromRel: null, entryKind: 'file', external: false, hash: h, mtimeMs: nf.mtimeMs }] }), 100 / scn.speed);
      scheduleOutline();
      return { hash: h, mtimeMs: nf.mtimeMs, sizeBytes: enc.encode(req.text).length } satisfies T.WriteResult;
    },
    fs_create: ({ req }: { req: { rel: string; kind: T.EntryKind } }) => {
      requireProject();
      if (files.has(req.rel)) throw err('exists', `${req.rel} existe déjà.`);
      if (req.kind === 'file') files.set(req.rel, { text: '', hash: hash(''), mtimeMs: Date.now(), eol: 'lf', encoding: 'utf-8' });
      emit('fs://changed', { changes: [{ rel: req.rel, kind: 'created', fromRel: null, entryKind: req.kind, external: false, hash: null, mtimeMs: Date.now() }] });
      return fsEntry(req.rel);
    },
    fs_rename: ({ req }: { req: { fromRel: string; toRel: string } }) => {
      const f = files.get(req.fromRel); if (!f) throw err('notFound', `Fichier introuvable : ${req.fromRel}`);
      if (files.has(req.toRel)) throw err('exists', `${req.toRel} existe déjà.`);
      files.delete(req.fromRel); files.set(req.toRel, f);
      emit('fs://changed', { changes: [{ rel: req.toRel, kind: 'renamed', fromRel: req.fromRel, entryKind: 'file', external: false, hash: f.hash, mtimeMs: Date.now() }] });
    },
    fs_delete: ({ req }: { req: { rel: string } }) => {
      if (!files.delete(req.rel)) throw err('notFound', `Fichier introuvable : ${req.rel}`);
      emit('fs://changed', { changes: [{ rel: req.rel, kind: 'removed', fromRel: null, entryKind: 'file', external: false, hash: null, mtimeMs: null }] });
    },
    compile_start: ({ req }: { req: T.CompileStartReq }) => {
      requireProject();
      if (!rootInfo().rootRel) throw err('invalidArgument', 'Aucun document racine.');
      const jobId = uuid();
      if (running) {
        if (req.trigger === 'manual' || req.trigger === 'manualNoView') {
          const cur = running; cur.cancelled = true; finish(cur, 'cancelled');
          startJob(req.kind, req.trigger, jobId);
          return { jobId, state: 'started', replacedJobId: cur.started.jobId } satisfies T.CompileAck;
        }
        const replaced = queued?.jobId ?? null;
        queued = { kind: req.kind, trigger: req.trigger, jobId };
        return { jobId, state: 'queued', replacedJobId: replaced } satisfies T.CompileAck;
      }
      setTimeout(() => startJob(req.kind, req.trigger, jobId), 5);
      return { jobId, state: 'started', replacedJobId: null } satisfies T.CompileAck;
    },
    compile_cancel: () => {
      queued = null;
      if (!running) return false;
      const j = running; j.cancelled = true; finish(j, 'cancelled'); return true;
    },
    compile_status: (): T.CompileStatus => ({ running: running?.started ?? null, queued: queued ? { kind: queued.kind, trigger: queued.trigger } : null, last, lastSuccessPdf }),
    compile_recipes: () => scn.has('noTex') ? RECIPES.map((r) => ({ ...r, available: false, unavailableReason: 'Aucune distribution TeX trouvée.' })) : RECIPES,
    compile_log_read: ({ req }: { req: { jobId?: string | null } }) => ({ jobId: req.jobId ?? last?.jobId ?? 'initial', text: lastLog, truncated: false }),
    pdf_open_external: () => { requireProject(); if (!lastSuccessPdf) throw err('notFound', 'Aucun PDF compilé.'); return null; },
    pdf_open_existing: () => { requireProject(); return lastSuccessPdf ? { ...lastSuccessPdf, stale: scn.has('compileFailure') } : null; },
    async synctex_forward({ req }: { req: T.SyncForwardReq }) {
      if (!currentBuild) throw err('unavailable', 'SyncTeX indisponible : compilez avec -synctex=1 (la recette par défaut le fait).');
      const t0 = performance.now();
      await delay(3);
      const table = SYNCTEX[req.rel] ?? {};
      let rects: T.PdfRect[] = [];
      for (let d = 0; d <= 5 && !rects.length; d++) rects = table[String(req.line + d)] ?? (d ? table[String(req.line - d)] ?? [] : []);
      rects = rects.length ? mergeRects(rects) : [];
      synctexMs.push(performance.now() - t0);
      return { buildId: currentBuild, rects };
    },
    async synctex_inverse({ req }: { req: T.SyncInverseReq }) {
      if (!currentBuild) throw err('unavailable', 'SyncTeX indisponible.');
      if (req.buildId !== currentBuild && req.buildId !== previousBuild) throw err('stale', 'Index SyncTeX périmé.');
      const t0 = performance.now();
      await delay(3);
      let best: { rel: string; line: number; area: number } | null = null;
      let near: { rel: string; line: number; dist: number } | null = null;
      for (const [rel, table] of Object.entries(SYNCTEX)) {
        for (const [ln, rects] of Object.entries(table)) {
          for (const r of rects) {
            if (r.page !== req.page || r.height > 120) continue;
            const inside = req.x >= r.x && req.x <= r.x + r.width && req.y >= r.y && req.y <= r.y + r.height;
            const area = r.width * r.height;
            if (inside && (!best || area < best.area)) best = { rel, line: Number(ln), area };
            const dist = Math.abs(req.y - (r.y + r.height)) * 4 + Math.max(0, r.x - req.x, req.x - r.x - r.width);
            if (!near || dist < near.dist) near = { rel, line: Number(ln), dist };
          }
        }
      }
      synctexMs.push(performance.now() - t0);
      const hit = best ?? near;
      if (!hit) return null;
      return { file: { rel: hit.rel, abs: PROJECT_DIR + '\\' + hit.rel.replaceAll('/', '\\') }, line: hit.line, column: null } satisfies T.SyncInverseResult;
    },
    synctex_status: (): T.SynctexStatus => ({ available: !!currentBuild, backend: currentBuild ? 'native' : null, buildId: currentBuild, medianQueryMs: median(synctexMs), reason: currentBuild ? null : 'Aucun index : compilez le document.' }),
    pty_profiles: () => profiles(),
    pty_spawn({ req, onData }: { req: T.PtySpawnReq; onData: ChannelLike<T.PtyData> }) {
      const prof = profiles().find((p) => p.id === req.profileId);
      if (!prof) throw err('notFound', `Profil inconnu : ${req.profileId}`);
      if (!prof.available) throw err('unavailable', prof.unavailableReason ?? 'Exécutable introuvable.');
      const n = [...ptys.values()].filter((p) => p.profile === prof.id).length + 1;
      const session: T.PtySession = { sessionId: uuid(), profileId: prof.id, title: `${prof.id === 'claude' ? 'claude' : prof.label} ${n}`, pid: 4000 + Math.floor(Math.random() * 5000), cwd: PROJECT_DIR, exe: prof.resolvedExe ?? prof.command, startedAtMs: Date.now() };
      const p: PtyMock = { session, channel: onData, line: '', backlog: '', profile: prof.id, running: prof.id === 'claude' };
      ptys.set(session.sessionId, p);
      setTimeout(() => { ptyOut(p, TERMINAL_BANNER[prof.id] ?? ''); ptyOut(p, prompt(p)); }, 60 / scn.speed);
      return session;
    },
    pty_write({ req }: { req: { sessionId: string; data: string } }) {
      const p = ptys.get(req.sessionId); if (!p) throw err('notFound', 'Session terminée.');
      for (const ch of req.data) {
        if (ch === '\r') { ptyOut(p, '\r\n'); const l = p.line; p.line = ''; runLine(p, l); }
        else if (ch === '\x7f' || ch === '\b') { if (p.line) { p.line = p.line.slice(0, -1); ptyOut(p, '\b \b'); } }
        else if (ch === '\x03') { p.line = ''; ptyOut(p, '^C\r\n' + prompt(p)); }
        else if (ch === '\x1b') { /* séquences d'échappement ignorées */ }
        else if (ch >= ' ' || ch === '\t') { p.line += ch; ptyOut(p, ch); }
      }
    },
    pty_resize: ({ req }: { req: { sessionId: string; cols: number; rows: number } }) => {
      if (!ptys.has(req.sessionId)) throw err('notFound', 'Session terminée.');
      if (req.cols < 2 || req.rows < 1) throw err('invalidArgument', 'Taille invalide.');
    },
    pty_kill: ({ req }: { req: { sessionId: string } }) => {
      if (!ptys.delete(req.sessionId)) throw err('notFound', 'Session terminée.');
      setTimeout(() => emit('pty://exit', { sessionId: req.sessionId, exitCode: null }), 20);
    },
    pty_list: () => [...ptys.values()].map((p) => p.session),
    pty_attach: ({ req, onData }: { req: { sessionId: string }; onData: ChannelLike<T.PtyData> }) => {
      const p = ptys.get(req.sessionId); if (!p) throw err('notFound', 'Session terminée.');
      p.channel = onData; return { session: p.session, backlog: p.backlog } satisfies T.PtyAttachResult;
    },
    pty_foreground: ({ req }: { req: { sessionId: string } }) => {
      const p = ptys.get(req.sessionId); if (!p) throw err('notFound', 'Session terminée.');
      return { running: p.profile === 'claude' || p.running, name: p.profile === 'claude' ? 'claude' : null, pid: p.profile === 'claude' ? p.session.pid + 1 : null };
    },
    async ollama_status() { await delay(30); return ollamaStatusObj(); },
    async ollama_start_server() {
      if (ollamaState === 'notInstalled') throw err('unavailable', 'Ollama n\'est pas installé.');
      ollamaState = 'starting'; emit('ollama://status', ollamaStatusObj());
      setTimeout(() => { ollamaState = 'online'; emit('ollama://status', ollamaStatusObj()); }, 1500 / scn.speed);
      return ollamaStatusObj();
    },
    ollama_list_models: () => {
      if (ollamaState !== 'online') throw err('ollamaOffline', `Ollama ne répond pas sur ${effective()['ai.ollamaHost'].replace(/^https?:\/\//, '')}.`);
      return models();
    },
    ollama_pull({ req }: { req: { model: string } }) {
      if (ollamaState !== 'online') throw err('ollamaOffline', 'Ollama ne répond pas.');
      const pullId = uuid(); const st = { cancelled: false }; pulls.set(pullId, st);
      const total = req.model.includes('9b') ? 5_400_000_000 : 2_600_000_000;
      let done = 0;
      const tick = () => {
        if (st.cancelled) { emit('ollama://pull-done', { pullId, model: req.model, ok: false, error: err('cancelled', 'Téléchargement annulé.') }); return; }
        done = Math.min(total, done + total / 24);
        emit('ollama://pull-progress', { pullId, model: req.model, status: done < total ? 'pulling' : 'success', completedBytes: done, totalBytes: total });
        if (done >= total) {
          if (!MODELS.some((m) => m.name === req.model)) MODELS.push({ ...MODELS[1], name: req.model, digest: uuid().slice(0, 6), loaded: false });
          emit('ollama://pull-done', { pullId, model: req.model, ok: true, error: null });
        } else setTimeout(tick, 250 / scn.speed);
      };
      setTimeout(tick, 250 / scn.speed);
      return { pullId };
    },
    ollama_pull_cancel: ({ req }: { req: { pullId: string } }) => { const p = pulls.get(req.pullId); if (!p) throw err('notFound', 'Téléchargement inconnu.'); p.cancelled = true; },
    ai_chat_start({ req, onEvent }: { req: T.ChatStartReq; onEvent: ChannelLike<T.ChatStreamEvent> }) {
      // Palier 1b : providerId distant => routage vers le fournisseur distant simulé.
      const prov = req.providerId && req.providerId !== OLLAMA_PROVIDER_ID ? findProvider(req.providerId) : null;
      if (prov && isRemoteKind(prov.kind)) return remoteChat(prov, req, onEvent);
      if (ollamaState !== 'online') throw err('ollamaOffline', `Ollama ne répond pas sur ${effective()['ai.ollamaHost'].replace(/^https?:\/\//, '')}.`);
      const model = models().find((m) => m.name === req.model);
      if (!model) throw err('modelNotFound', `Modèle introuvable : ${req.model}`);
      const requestId = uuid();
      const st: { cancelled: boolean; timer?: ReturnType<typeof setTimeout> } = { cancelled: false };
      chatReqs.set(requestId, st);
      const t0 = performance.now();
      const userText = req.messages.filter((m) => m.role === 'user').at(-1)?.content ?? '';
      const promptChars = req.messages.reduce((n, m) => n + m.content.length, 0);
      const ctxTokens = Math.ceil(promptChars / 3.5);
      let reply = req.format ? JSON.stringify(buildFix(userText)) : /bonjour|salut/i.test(userText) && userText.length < 40 ? 'Bonjour. Je peux expliquer une erreur, réécrire une sélection ou proposer une modification sous forme de diff.\n\n```latex\n\\section{Agent}\n```' : /explique|expliquer/i.test(userText) ? explainReply(userText) : CHAT_REPLY;
      if (ctxTokens > req.options.numCtx) reply = '';
      const chunks = reply.match(/[\s\S]{1,14}/g) ?? [];
      let i = 0;
      const needLoad = !loaded.has(req.model);
      const start = () => {
        if (ctxTokens > req.options.numCtx) {
          onEvent.onmessage({ type: 'done', stats: { promptTokens: req.options.numCtx, evalTokens: 0, loadMs: 0, promptEvalMs: 800, evalMs: 0, totalMs: 900, firstTokenMs: null, tokensPerSecond: null }, doneReason: 'length' });
          return;
        }
        const step = () => {
          if (st.cancelled) return;
          if (i < chunks.length) {
            onEvent.onmessage({ type: 'delta', content: chunks[i++], thinking: null });
            st.timer = setTimeout(step, 28 / scn.speed);
          } else {
            const total = performance.now() - t0;
            onEvent.onmessage({ type: 'done', stats: { promptTokens: ctxTokens, evalTokens: Math.ceil(reply.length / 3.5), loadMs: needLoad ? 1800 : 0, promptEvalMs: 240, evalMs: total - 300, totalMs: total, firstTokenMs: 310, tokensPerSecond: 38.4 }, doneReason: 'stop' });
            chatReqs.delete(requestId);
          }
        };
        st.timer = setTimeout(step, 280 / scn.speed);
      };
      if (needLoad) {
        setTimeout(() => onEvent.onmessage({ type: 'loading', model: req.model, sizeBytes: model.sizeBytes }), 10);
        st.timer = setTimeout(() => { loaded.add(req.model); emit('ollama://status', ollamaStatusObj()); start(); }, 1800 / scn.speed);
      } else setTimeout(start, 10);
      (st as any).channel = onEvent;
      return { requestId };
    },
    ai_chat_cancel: ({ req }: { req: { requestId: string } }) => {
      const st = chatReqs.get(req.requestId) as any;
      if (!st) return;
      st.cancelled = true; clearTimeout(st.timer); chatReqs.delete(req.requestId);
      st.channel?.onmessage({ type: 'error', error: err('cancelled', 'Génération arrêtée.') });
    },
    chat_list: () => [...conversations.values()].map((c) => c.meta).sort((a, b) => b.updatedAtMs - a.updatedAtMs),
    chat_create: ({ req }: { req: { title: string; model: string | null } }) => {
      const meta: T.ConversationMeta = { id: uuid(), title: req.title, model: req.model, createdAtMs: Date.now(), updatedAtMs: Date.now(), turnCount: 0 };
      conversations.set(meta.id, { meta, turns: [] }); return meta;
    },
    chat_load: ({ req }: { req: { id: string } }) => { const c = conversations.get(req.id); if (!c) throw err('notFound', 'Conversation introuvable.'); return c; },
    chat_append: ({ req }: { req: { id: string; turns: T.ChatTurnRecord[] } }) => {
      const c = conversations.get(req.id); if (!c) throw err('notFound', 'Conversation introuvable.');
      c.turns.push(...req.turns); c.meta = { ...c.meta, updatedAtMs: Date.now(), turnCount: c.turns.length }; return c.meta;
    },
    // ---- fournisseurs d'IA (Palier 1b)
    provider_list: (): T.ProviderInfo[] => providerConfigs.map(providerInfo),
    provider_upsert: ({ req }: { req: T.ProviderUpsertReq }): T.ProviderInfo => {
      if (!req.id) throw err('invalidArgument', 'Identifiant de fournisseur manquant.');
      if (!req.label.trim()) throw err('invalidArgument', 'Le libellé du fournisseur est obligatoire.');
      if (isRemoteKind(req.kind) && !/^https?:\/\//.test(req.baseUrl)) {
        throw err('invalidArgument', "L'URL de base doit commencer par http:// ou https://.");
      }
      // Le fournisseur Ollama intégré reste de type ollama.
      const kind = req.id === OLLAMA_PROVIDER_ID ? 'ollama' : req.kind;
      const next: ProviderConfig = { id: req.id, kind, label: req.label.trim(), baseUrl: req.baseUrl.trim(), enabled: req.enabled, defaultModel: req.defaultModel };
      const i = providerConfigs.findIndex((p) => p.id === req.id);
      if (i >= 0) providerConfigs[i] = next; else providerConfigs.push(next);
      saveProviders();
      return providerInfo(next);
    },
    provider_remove: ({ req }: { req: { id: string } }) => {
      if (req.id === OLLAMA_PROVIDER_ID) throw err('invalidArgument', 'Le fournisseur Ollama intégré ne peut pas être supprimé.');
      const i = providerConfigs.findIndex((p) => p.id === req.id);
      if (i < 0) throw err('notFound', `Fournisseur introuvable : ${req.id}`);
      providerConfigs.splice(i, 1);
      providerKeys.delete(req.id); // la suppression du fournisseur efface sa clé
      saveProviders();
    },
    provider_set_key: ({ req }: { req: { id: string; key: string } }) => {
      const p = findProvider(req.id);
      if (!p) throw err('notFound', `Fournisseur introuvable : ${req.id}`);
      // La vraie clé n'est jamais stockée : seul un booléen hasKey est mémorisé.
      if (req.key && req.key.trim()) providerKeys.add(req.id); else providerKeys.delete(req.id);
    },
    async provider_models({ req }: { req: { id: string } }): Promise<T.ModelInfo[]> {
      const p = findProvider(req.id);
      if (!p) throw err('notFound', `Fournisseur introuvable : ${req.id}`);
      await delay(260);
      if (!isRemoteKind(p.kind)) {
        // Ollama intégré : même comportement que ollama_list_models.
        if (ollamaState !== 'online') throw err('ollamaOffline', `Ollama ne répond pas sur ${effective()['ai.ollamaHost'].replace(/^https?:\/\//, '')}.`);
        return models();
      }
      const host = p.baseUrl.replace(/^https?:\/\//, '');
      if (!providerKeys.has(p.id)) throw err('restricted', 'Clé API requise pour interroger ce fournisseur.');
      if (scn.has('providerUnreachable')) throw err('network', `Hôte injoignable : ${host} ne répond pas.`);
      if (scn.has('providerNoModels')) return [];
      return remoteModelsFor(p.kind);
    },
    // ---- Base de connaissances (Palier 2)
    kb_search: ({ req }: { req: T.KbSearchReq }): T.KbSearchHit[] => {
      const q = req.query.trim();
      if (!q) return [];
      return kbDocs
        .filter((d) => d.title.toLowerCase().includes(q.toLowerCase()) || d.content.toLowerCase().includes(q.toLowerCase()))
        .slice(0, Math.max(1, Math.min(req.limit, 500)))
        .map((d, i) => ({
          docId: i + 1, sourceKind: d.sourceKind, sourcePath: d.sourcePath, title: d.title,
          snippet: d.content.slice(0, 160), score: 1 / (1 + i), meta: d.meta,
        }));
    },
    kb_ingest_folder: (_: { req: T.KbIngestFolderReq }): T.KbIngestionSummary => {
      // Simulation : 2 ajouts fictifs à chaque appel, pas de persistance côté mock.
      return { added: 2, updated: 0, skippedSame: 0, errors: 0 };
    },
    kb_stats: (): T.KbStatsInfo => {
      const byKind: Record<string, number> = {};
      for (const d of kbDocs) byKind[d.sourceKind] = (byKind[d.sourceKind] ?? 0) + 1;
      return {
        documents: kbDocs.length,
        bytesTotal: kbDocs.reduce((a, d) => a + d.content.length, 0),
        bySourceKind: Object.entries(byKind).map(([kind, count]) => ({ kind, count })),
      };
    },
    kb_embed_pending: ({ req }: { req: T.KbEmbedPendingReq }): T.KbEmbedPendingRes => {
      // Simulation : traite jusqu'à `batch` documents, borné par la taille du corpus mocké.
      return { processed: Math.min(req.batch, kbDocs.length) };
    },
  };

  // Conversation d'exemple pour l'historique
  {
    const meta: T.ConversationMeta = { id: 'conv-demo', title: 'Pourquoi siunitx aligne mal la colonne', model: 'qwen3.5:9b', createdAtMs: Date.now() - 86_400_000, updatedAtMs: Date.now() - 86_400_000, turnCount: 2 };
    conversations.set(meta.id, { meta, turns: [
      { id: 't1', role: 'user', content: 'Pourquoi siunitx aligne mal la colonne Masse ?', model: null, atMs: meta.createdAtMs, chips: [], stats: null, error: null },
      { id: 't2', role: 'assistant', content: 'La colonne `S` sans `table-format` réserve une largeur par défaut. Ajoutez `S[table-format=3.0]`.', model: 'qwen3.5:9b', atMs: meta.createdAtMs + 4000, chips: [], stats: null, error: null },
    ] });
  }

  const metricMarks: T.MetricMark[] = [];
  const hardware: T.HardwareInfo = { ramBytes: 16 * 1024 ** 3, cpuLogical: 12, gpus: [{ name: 'Intel(R) Iris(R) Xe Graphics', dedicatedVramBytes: 128 * 1024 ** 2, integrated: true }], onBattery: false, powerSaver: false, recommendedPreset: 'portable' };
  const texDist = (): T.TexDistribution => scn.has('noTex')
    ? { kind: 'none', year: null, version: null, binDir: null, tools: {}, perlUsable: false, miktexAutoInstall: null, tectonicVersion: null }
    : { kind: 'miktex', year: null, version: '25.4', binDir: 'C:\\Users\\iker\\AppData\\Local\\Programs\\MiKTeX\\miktex\\bin\\x64', tools: { pdflatex: 'pdflatex.exe', xelatex: 'xelatex.exe', lualatex: 'lualatex.exe', biber: 'biber.exe', synctex: 'synctex.exe', latexmk: 'latexmk.exe' }, perlUsable: true, miktexAutoInstall: 'ask', tectonicVersion: null };
  const envItems = (): T.EnvItem[] => {
    const noTex = scn.has('noTex');
    const ol: T.EnvItem = ollamaState === 'notInstalled'
      ? { id: 'ollama', state: 'missing', label: 'Ollama', version: null, path: null, detail: 'ollama introuvable dans le PATH', actions: [{ type: 'link', label: 'Installer Ollama', url: 'https://ollama.com/download' }] }
      : ollamaState === 'online'
        ? { id: 'ollama', state: 'found', label: 'Ollama', version: '0.40.1', path: null, detail: '127.0.0.1:11434, 4 modèles installés', actions: [] }
        : { id: 'ollama', state: 'warning', label: 'Ollama', version: '0.40.1', path: null, detail: 'installé, arrêté : 127.0.0.1:11434 ne répond pas', actions: [{ type: 'command', label: 'Démarrer ollama serve', command: 'ollamaStart' }] };
    return [
      noTex
        ? { id: 'texDistribution', state: 'missing', label: 'Distribution TeX', version: null, path: null, detail: 'Aucune distribution TeX trouvée', actions: [{ type: 'link', label: 'Installer MiKTeX', url: 'https://miktex.org/download' }, { type: 'link', label: 'Installer TeX Live', url: 'https://tug.org/texlive/windows.html' }, { type: 'command', label: 'Indiquer un chemin', command: 'setTexPath' }] }
        : { id: 'texDistribution', state: 'found', label: 'Distribution TeX', version: 'MiKTeX 25.4', path: '%LOCALAPPDATA%\\Programs\\MiKTeX\\miktex\\bin\\x64', detail: null, actions: [{ type: 'command', label: 'Changer', command: 'setTexPath' }] },
      { id: 'latexmk', state: noTex ? 'missing' : 'found', label: 'latexmk', version: noTex ? null : '4.86', path: null, detail: noTex ? null : 'Perl détecté (Strawberry Perl 5.40)', actions: [] },
      { id: 'engines', state: noTex ? 'missing' : 'found', label: 'pdfLaTeX, XeLaTeX, LuaLaTeX', version: noTex ? null : 'trouvés', path: null, detail: noTex ? null : 'biber 2.21, synctex 1.21', actions: [] },
      { id: 'tectonic', state: 'missing', label: 'Tectonic', version: null, path: null, detail: 'Secours sans distribution, XeTeX uniquement', actions: [{ type: 'command', label: 'Télécharger (20 Mo)', command: 'tectonicDownload' }] },
      ol,
      { id: 'claude', state: 'found', label: 'Claude Code', version: '2.4.1', path: '%USERPROFILE%\\.local\\bin\\claude.exe', detail: null, actions: [] },
      { id: 'codex', state: 'missing', label: 'Codex', version: null, path: null, detail: 'codex introuvable dans le PATH', actions: [{ type: 'link', label: 'Documentation', url: 'https://github.com/openai/codex' }] },
      { id: 'git', state: 'found', label: 'Git', version: '2.51', path: 'C:\\Program Files\\Git\\cmd', detail: null, actions: [] },
      { id: 'hardware', state: 'found', label: 'Matériel', version: '16 Go de RAM', path: null, detail: 'GPU intégré, préréglage proposé : Portable', actions: [] },
    ];
  };

  function buildFix(userText: string) {
    const m = userText.match(/([\w/.-]+\.tex):(\d+)/);
    const fix = structuredClone(FIX_REPLY);
    if (m) {
      const rel = m[1]; const line = Number(m[2]);
      const src = textOf(rel).split('\n')[line - 1] ?? '';
      let repl = src.replace(/\\undefined\w*\s?/g, '');
      const d = (repl.replace(/\\\$/g, '').match(/\$/g) ?? []).length;
      if (d % 2 === 1) {
        repl = repl.replace(/\$([^$]*?)(\s+soit|\s*$)/, '$$$1$$$2');
        fix.explanation = 'Le `$` ouvre le mode math mais ne le referme pas : un `$` fermant est ajouté avant « soit ».';
      }
      fix.edits = [{ file: rel, startLine: line, endLine: line, replacement: repl }];
    }
    return fix;
  }
  function explainReply(userText: string) {
    if (/Missing \$/.test(userText)) return 'TeX a rencontré une commande réservée au mode math (ici `\\%` suivi de texte) alors qu\'un `$` a ouvert le mode math sans le refermer. TeX insère alors un `$` de lui-même et signale l\'erreur.\n\nCorrigez en refermant le mode math juste après la valeur : `$30\\%$`. Avec siunitx, préférez `\\qty{30}{\\percent}`, qui gère l\'espace et la typographie française.';
    return 'La séquence de contrôle n\'est définie par aucun paquet chargé dans le préambule. Vérifiez l\'orthographe, ou ajoutez le paquet qui la fournit.\n\nSi c\'est une macro personnelle, définissez-la dans `iker.sty` avec `\\newcommand`.';
  }

  // ------------------------------------------------------------------ fenêtre simulée
  let maximized = true;
  let fullscreen = false;
  const win: WindowApi = {
    minimize: async () => undefined,
    toggleMaximize: async () => { maximized = !maximized; },
    isMaximized: async () => maximized,
    close: async () => { document.body.dataset.closed = '1'; },
    startDragging: async () => undefined,
    setFullscreen: async (v) => { fullscreen = v; try { if (v) await document.documentElement.requestFullscreen?.(); else if (document.fullscreenElement) await document.exitFullscreen(); } catch { /* refusé hors geste */ } },
    isFullscreen: async () => fullscreen,
    show: async () => undefined,
    onCloseRequested: async () => () => undefined,
    onResized: async (cb) => { window.addEventListener('resize', cb); return () => window.removeEventListener('resize', cb); },
  };

  let chanId = 1;
  const b: Backend = {
    kind: 'mock',
    async invoke<R>(cmd: string, args?: Record<string, unknown>): Promise<R> {
      const h = handlers[cmd];
      if (!h) throw err('internal', `Commande inconnue : ${cmd}`);
      const res = await h(args ?? {});
      return (res === undefined ? null : structuredCloneSafe(res)) as R;
    },
    async listen<P>(event: string, cb: (p: P) => void): Promise<Unlisten> {
      let set = listeners.get(event);
      if (!set) listeners.set(event, (set = new Set()));
      const l = cb as Listener;
      set.add(l);
      return () => set!.delete(l);
    },
    channel<M>(onmessage: (m: M) => void): ChannelLike<M> {
      return { id: chanId++, onmessage };
    },
    window: win,
  };

  // Accès de débogage et d'automatisation des captures
  if (typeof window !== 'undefined') {
    (window as any).__cartoucheMock = { agentWrite, emit, scenario: [...scn.names], files, handlers, startOllama: () => handlers.ollama_start_server({}) };
  }
  // Toutes les commandes du contrat doivent avoir une implémentation simulée.
  const missing = COMMAND_NAMES.filter((c) => !handlers[c]);
  if (missing.length) console.error('Backend simulé incomplet :', missing);
  return b;
}

function structuredCloneSafe<V>(v: V): V {
  try {
    return structuredClone(v);
  } catch {
    return v;
  }
}

function median(xs: number[]): number | null {
  if (!xs.length) return null;
  const s = [...xs].sort((a, b) => a - b);
  return +s[Math.floor(s.length / 2)].toFixed(2);
}

function mergeRects(rects: T.PdfRect[]): T.PdfRect[] {
  // Fusion par page et ligne de base (SYN-02)
  const byKey = new Map<string, T.PdfRect>();
  for (const r of rects) {
    const k = `${r.page}:${Math.round(r.y + r.height)}`;
    const e = byKey.get(k);
    if (!e) byKey.set(k, { ...r });
    else {
      const x1 = Math.min(e.x, r.x); const x2 = Math.max(e.x + e.width, r.x + r.width);
      const y1 = Math.min(e.y, r.y); const y2 = Math.max(e.y + e.height, r.y + r.height);
      Object.assign(e, { x: x1, y: y1, width: x2 - x1, height: y2 - y1 });
    }
  }
  return [...byKey.values()].sort((a, b) => a.page - b.page || a.y - b.y);
}
