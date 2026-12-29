// The page played as a visitor would, in a real browser and on the real test network.
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: 'web/e2e',
  timeout: 240_000,
  expect: { timeout: 60_000 },
  workers: 2,
  reporter: 'list',
  use: { actionTimeout: 15_000, baseURL: 'http://localhost:4102', screenshot: 'only-on-failure' },
  webServer: { command: 'npm start', url: 'http://localhost:4102', reuseExistingServer: true },
  projects: [
    { name: 'computer', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } } },
    { name: 'safari', use: { ...devices['Desktop Safari'], viewport: { width: 1280, height: 800 } } },
    { name: 'phone', use: { ...devices['iPhone 15'] } },
  ],
});
