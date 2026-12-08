import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './e2e',
  workers: 1,
  retries: 0,
  reporter: [['json', { outputFile: '.policy-reports/e2e.json' }]],
  use: { baseURL: 'http://127.0.0.1:4190', headless: true },
  webServer: {
    command: 'node node_modules/vite/bin/vite.js dev --host 127.0.0.1 --port 4190 --strictPort',
    url: 'http://127.0.0.1:4190',
    reuseExistingServer: false,
  },
});
