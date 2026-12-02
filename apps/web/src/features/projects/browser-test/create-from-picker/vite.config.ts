import { fileURLToPath } from 'node:url';
import tailwind from '@tailwindcss/vite';
import { defineConfig, type Plugin } from 'vite';
import solidPlugin from 'vite-plugin-solid';
import solidSvg from 'vite-plugin-solid-svg';
import tsconfigPaths from 'vite-tsconfig-paths';

const directory = fileURLToPath(new URL('.', import.meta.url));
const webDirectory = fileURLToPath(new URL('../../../../../', import.meta.url));
const workspaceDirectory = fileURLToPath(
  new URL('../../../../../../../', import.meta.url)
);
const projectsDirectory = fileURLToPath(new URL('../../', import.meta.url));

// The project create, and the Projects provider around the composer dialog,
// become in-memory stand-ins; the picker, its create row, the dialog and the
// composer stay real.
const STAND_INS: Record<string, string> = {
  [`${projectsDirectory}queries/create-project.ts`]: `${directory}stand-ins.ts`,
};
const DIALOG = `${projectsDirectory}create-project-dialog.tsx`;
const PROJECTS = `${projectsDirectory}projects.tsx`;

function standIns(): Plugin {
  return {
    name: 'create-from-picker-stand-ins',
    enforce: 'pre',
    async resolveId(source, importer, options) {
      if (importer?.startsWith(directory)) return null;
      const resolved = await this.resolve(source, importer, {
        ...options,
        skipSelf: true,
      });
      if (!resolved) return null;
      if (importer === DIALOG && resolved.id === PROJECTS)
        return `${directory}projects-stand-in.tsx`;
      return STAND_INS[resolved.id] ?? null;
    },
  };
}

export default defineConfig({
  root: directory,
  cacheDir: `${directory}/.vite`,
  plugins: [
    standIns(),
    solidPlugin(),
    solidSvg({ defaultAsComponent: true }),
    tsconfigPaths({ projects: [`${webDirectory}/tsconfig.json`] }),
    tailwind(),
  ],
  resolve: {
    dedupe: ['solid-js'],
    alias: [{ find: 'loro-crdt', replacement: 'loro-crdt/base64' }],
  },
  optimizeDeps: { rolldownOptions: { transform: { target: 'esnext' } } },
  server: {
    host: '127.0.0.1',
    strictPort: true,
    fs: { allow: [workspaceDirectory] },
  },
});
