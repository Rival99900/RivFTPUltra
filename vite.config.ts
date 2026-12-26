import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

// `npm run bridge` serves the engine on 4180, so the interface also runs in a normal browser.
const bridge = 'http://127.0.0.1:4180';

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, proxy: { '/call': bridge, '/events': bridge } },
  build: { target: 'es2022', chunkSizeWarningLimit: 900 },
  test: { include: ['src/**/*.test.ts', 'tests/release/*.test.ts'] },
});
