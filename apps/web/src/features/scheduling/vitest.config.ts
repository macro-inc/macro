import { fileURLToPath } from 'node:url';
import solidPlugin from 'vite-plugin-solid';
import solidSvg from 'vite-plugin-solid-svg';
import tsconfigPaths from 'vite-tsconfig-paths';
import { defineConfig } from 'vitest/config';
import { sandboxedFrameBundleForTests } from '../../../scripts/sandboxed-frame-bundle';

export default defineConfig({
  root: fileURLToPath(new URL('../../..', import.meta.url)),
  plugins: [
    sandboxedFrameBundleForTests(),
    tsconfigPaths(),
    solidPlugin(),
    solidSvg({ defaultAsComponent: true }),
  ],
  ssr: { resolve: { conditions: ['browser', 'development'] } },
  test: {
    name: 'scheduling',
    environment: 'jsdom',
    // Keep Stepper transitions on the same browser Solid runtime as the editor.
    deps: { optimizer: { client: { enabled: false } } },
    server: {
      deps: {
        inline: [
          'solid-transition-group',
          '@solid-primitives/refs',
          '@solid-primitives/transition-group',
        ],
      },
    },
    include: [
      'src/features/scheduling/**/*.{test,spec}.{ts,tsx}',
      'src/lib/core/component/AI/component/tool/BookingLinks.test.tsx',
    ],
  },
});
