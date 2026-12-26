import { defineConfig } from '@playwright/test';

// The real interface and the real engine, against the servers of tests/servers/lab.sh.
export default defineConfig({
  testDir: '.',
  outputDir: './results',
  globalSetup: './build.ts',
  // Each worker has an engine and a home of its own, so the tests run side by side.
  fullyParallel: true,
  workers: 4,
  timeout: 30_000,
  use: {
    viewport: { width: 1240, height: 780 },
    launchOptions: { executablePath: process.env.PLAYWRIGHT_CHROME || undefined },
  },
});
