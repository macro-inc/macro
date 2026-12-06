import { defineConfig } from '@playwright/test';
import base from './playwright.config';

/** `pptx-perf.browser.bench.ts` only: engine timings, not a test. */
export default defineConfig({
  ...base,
  testMatch: '*.browser.bench.ts',
  timeout: 30 * 60_000,
});
