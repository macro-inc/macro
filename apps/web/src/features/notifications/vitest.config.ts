import solidPlugin from 'vite-plugin-solid';
import tsconfigPaths from 'vite-tsconfig-paths';
import { defineConfig } from 'vitest/config';
import { sandboxedFrameBundleForTests } from '../../../scripts/sandboxed-frame-bundle';

export default defineConfig({
  plugins: [sandboxedFrameBundleForTests(), tsconfigPaths(), solidPlugin()],
  test: {
    environment: 'jsdom',
    globals: true,
  },
} as any);
