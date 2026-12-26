import { defineConfig } from '@playwright/test';

// The real interface and the real engine, against the servers of tests/servers/lab.sh.
export default defineConfig({
  testDir: 'tests/ui',
  workers: 1,
  timeout: 40_000,
  use: {
    baseURL: 'http://127.0.0.1:4181',
    viewport: { width: 1240, height: 780 },
    launchOptions: { executablePath: process.env.PLAYWRIGHT_CHROME || undefined },
  },
  webServer: {
    command: 'npm run build && cargo run -q -p rivftp-bridge',
    url: 'http://127.0.0.1:4181',
    timeout: 300_000,
    env: {
      RIVFTP_DATA: '/tmp/rivftp-lab/app-data',
      RIVFTP_BRIDGE_PORT: '4181',
      HOME: '/tmp/rivftp-lab/home',
    },
  },
});
