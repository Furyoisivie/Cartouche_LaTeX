// SPDX-License-Identifier: GPL-3.0-or-later
// Point unique d'accès au transport IPC. En mode simulé (VITE_IPC_MOCK=1), le backend en mémoire
// de `./mock` remplace invoke, listen, Channel et les API de fenêtre. Le branchement est résolu
// à la compilation (__IPC_MOCK__), le code simulé n'est donc jamais présent dans le build réel.

export type Unlisten = () => void;

export interface ChannelLike<T> {
  readonly id: number;
  onmessage: (msg: T) => void;
}

export interface WindowApi {
  minimize(): Promise<void>;
  toggleMaximize(): Promise<void>;
  isMaximized(): Promise<boolean>;
  close(): Promise<void>;
  startDragging(): Promise<void>;
  setFullscreen(v: boolean): Promise<void>;
  isFullscreen(): Promise<boolean>;
  show(): Promise<void>;
  onCloseRequested(cb: (ev: { preventDefault(): void }) => void | Promise<void>): Promise<Unlisten>;
  onResized(cb: () => void): Promise<Unlisten>;
}

export interface Backend {
  readonly kind: 'tauri' | 'mock';
  invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T>;
  listen<T>(event: string, cb: (payload: T) => void): Promise<Unlisten>;
  channel<T>(onmessage: (msg: T) => void): ChannelLike<T>;
  window: WindowApi;
}

let backendPromise: Promise<Backend> | null = null;

async function createTauriBackend(): Promise<Backend> {
  const core = await import('@tauri-apps/api/core');
  const ev = await import('@tauri-apps/api/event');
  const win = await import('@tauri-apps/api/window');
  const w = win.getCurrentWindow();
  return {
    kind: 'tauri',
    invoke: (cmd, args) => core.invoke(cmd, args),
    listen: async (event, cb) => {
      const un = await ev.listen(event, (e) => cb(e.payload as never));
      return un;
    },
    channel: <T>(onmessage: (m: T) => void) => {
      const c = new core.Channel<T>();
      c.onmessage = onmessage;
      return c as unknown as ChannelLike<T>;
    },
    window: {
      minimize: () => w.minimize(),
      toggleMaximize: () => w.toggleMaximize(),
      isMaximized: () => w.isMaximized(),
      close: () => w.close(),
      startDragging: () => w.startDragging(),
      setFullscreen: (v) => w.setFullscreen(v),
      isFullscreen: () => w.isFullscreen(),
      show: () => w.show(),
      onCloseRequested: (cb) => w.onCloseRequested((e) => cb(e)),
      onResized: (cb) => w.onResized(() => cb()),
    },
  };
}

export function backend(): Promise<Backend> {
  if (!backendPromise) {
    backendPromise = __IPC_MOCK__
      ? import('./mock/index').then((m) => m.createMockBackend())
      : createTauriBackend();
  }
  return backendPromise;
}

/** Utilisé par les tests pour injecter un backend. */
export function setBackendForTests(b: Backend): void {
  backendPromise = Promise.resolve(b);
}

export function isMock(): boolean {
  return __IPC_MOCK__;
}
