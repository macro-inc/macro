import { defineConfig } from 'vite';
import { createAppViteConfig } from '../../../../vite.base';

// Keep browser fixture optimization independent of a running native preview.
export default defineConfig(async (environment) => {
  const base = await createAppViteConfig()(environment);
  return {
    ...base,
    server: {
      ...base.server,
      host: '127.0.0.1',
    },
    cacheDir: 'node_modules/.vite-drive-view-tests',
    optimizeDeps: {
      ...base.optimizeDeps,
      entries: [
        'src/features/drive-view/browser-test/drive-redesign.html',
        'src/features/drive-view/browser-test/list-enter.html',
        'src/features/drive-view/browser-test/pdf-detail-frame.html',
        'src/features/drive-view/browser-test/unavailable-file-menu.html',
      ],
      include: [
        ...(base.optimizeDeps?.include ?? []),
        '@solid-primitives/keyed',
      ],
    },
  };
});
