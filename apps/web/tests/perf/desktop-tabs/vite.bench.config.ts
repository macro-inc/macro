// The app's own Vite config plus one transform that turns desktop tabs on in
// a plain browser. The harness copies this file into the app directory it
// builds (`apps/web` of any worktree) and runs `vite build -c` on the copy,
// so the bundle is that worktree's app, built as the local stack builds it,
// and no app source changes.
//
// Desktop tabs need the macOS desktop app: `desktopTabsSupported()` and
// `hasOverlayTitleBar()` (which shows the title bar holding the tab strip)
// both check `isPlatform('desktop') && osType() === 'macos'`. Faking the
// whole Tauri runtime would also reroute every request through the native
// HTTP plugin, so only these two answers are rewritten to `true`. If either
// function moves or is renamed, the build fails here instead of measuring a
// page without tabs.
import type { Plugin, UserConfig } from 'vite';
import { defineConfig } from 'vite';
import { createAppViteConfig } from './vite.base.ts';

type Rewrite = { file: string; pattern: RegExp; replacement: string };

const REWRITES: Rewrite[] = [
  {
    file: '/src/components/app/tab-layout/DesktopTabsController.tsx',
    pattern: /export function desktopTabsSupported\(\): boolean \{[^}]*\}/,
    replacement:
      'export function desktopTabsSupported(): boolean {\n  return true;\n}',
  },
  {
    file: '/src/lib/core/util/platform.ts',
    pattern: /export function hasOverlayTitleBar\(\): boolean \{[^}]*\}/,
    replacement:
      'export function hasOverlayTitleBar(): boolean {\n  return true;\n}',
  },
];

function desktopTabsInBrowser(): Plugin {
  const applied = new Set<string>();

  return {
    name: 'desktop-tabs-bench:tabs-in-browser',
    enforce: 'pre',
    transform(code, id) {
      const rewrite = REWRITES.find((candidate) =>
        id.split('?')[0].endsWith(candidate.file)
      );
      if (!rewrite) return null;

      if (!rewrite.pattern.test(code)) {
        this.error(
          `desktop-tabs bench: ${rewrite.file} no longer matches ${rewrite.pattern}; update REWRITES in tests/perf/desktop-tabs/vite.bench.config.ts`
        );
      }
      applied.add(rewrite.file);
      return { code: code.replace(rewrite.pattern, rewrite.replacement) };
    },
    buildEnd() {
      for (const rewrite of REWRITES) {
        if (!applied.has(rewrite.file)) {
          this.error(
            `desktop-tabs bench: ${rewrite.file} was not in the bundle; update REWRITES in tests/perf/desktop-tabs/vite.bench.config.ts`
          );
        }
      }
    },
  };
}

const app = createAppViteConfig();

export default defineConfig(async (env) => {
  const config: UserConfig = await app(env);
  const outDir = process.env.DESKTOP_TABS_BENCH_OUT_DIR;
  if (!outDir) throw new Error('DESKTOP_TABS_BENCH_OUT_DIR is not set');

  return {
    ...config,
    plugins: [desktopTabsInBrowser(), ...(config.plugins ?? [])],
    build: { ...config.build, outDir, emptyOutDir: true },
  };
});
