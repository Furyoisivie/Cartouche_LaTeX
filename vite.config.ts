// SPDX-License-Identifier: GPL-3.0-or-later
import { defineConfig } from 'vite';
import solid from 'vite-plugin-solid';
import { freezePrototypeCompat } from './scripts/freeze-prototype-compat.mjs';

const mock = process.env.VITE_IPC_MOCK === '1';

export default defineConfig({
  plugins: [solid(), freezePrototypeCompat()],
  // xterm.js passe par le plugin de compatibilité freezePrototype en développement aussi.
  optimizeDeps: { exclude: ['@xterm/xterm', '@xterm/addon-webgl'] },
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: '127.0.0.1' },
  preview: { port: 4173, strictPort: true, host: '127.0.0.1' },
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  define: { __IPC_MOCK__: JSON.stringify(mock) },
  worker: { format: 'es' },
  build: {
    target: 'chrome120',
    sourcemap: false,
    chunkSizeWarningLimit: 1500,
    assetsInlineLimit: 0,
    manifest: true,
  },
});
