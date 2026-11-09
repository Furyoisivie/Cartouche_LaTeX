// SPDX-License-Identifier: GPL-3.0-or-later
import { defineConfig } from 'vitest/config';
import solid from 'vite-plugin-solid';

export default defineConfig({
  // Pas de rechargement à chaud en test : sous Windows, le module virtuel `@solid-refresh` devient
  // l'URL invalide `file:///@solid-refresh` et fait échouer le chargement des suites qui importent un .tsx.
  plugins: [solid({ hot: false })],
  define: { __IPC_MOCK__: 'true' },
  test: {
    environment: 'jsdom',
    include: ['tests/unit/**/*.test.ts', 'tests/unit/**/*.test.tsx'],
    globals: false,
  },
  resolve: { conditions: ['development', 'browser'] },
});
