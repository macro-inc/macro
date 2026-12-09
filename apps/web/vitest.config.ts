import { createHash } from 'node:crypto';
import {
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import solidPlugin from 'vite-plugin-solid';
import solidSvg from 'vite-plugin-solid-svg';
import tsconfigPaths from 'vite-tsconfig-paths';
import { configDefaults, defineConfig } from 'vitest/config';
import { BaseSequencer, type TestSpecification } from 'vitest/node';
import { sandboxedFrameBundleForTests } from './scripts/sandboxed-frame-bundle';

const MODULE_CACHE_MAX_AGE_MS = 7 * 24 * 60 * 60 * 1000;

/**
 * The packages whose code decides how a module is transformed. A new version
 * of any of them starts a new cache key; any other dependency change keeps the
 * cache warm. Each entry is keyed by its module's own content, so an updated
 * dependency's files miss on their own, and Vitest 5.1 retransforms a cached
 * module whose imports no longer resolve to the same files.
 */
const TRANSFORM_PACKAGES = [
  'vitest',
  'vite',
  'rolldown',
  'esbuild',
  'vite-plugin-solid',
  'babel-preset-solid',
  'babel-plugin-jsx-dom-expressions',
  '@babel/core',
  'solid-js',
  'vite-plugin-solid-svg',
  'vite-tsconfig-paths',
];

/** `name`'s installed version, from this app's or the workspace's node_modules. */
function installedVersion(name: string): string {
  for (const base of ['./node_modules/', '../../node_modules/']) {
    try {
      const manifest = readFileSync(
        new URL(`${base}${name}/package.json`, import.meta.url),
        'utf8'
      );
      return String(JSON.parse(manifest).version);
    } catch {
      // Not installed under this base.
    }
  }
  return 'absent';
}

/**
 * Directory for Vitest's filesystem module cache, which `--fsModuleCache`
 * (the `test` script) turns on for every project. Entries live under a key of
 * the transform toolchain's versions (`TRANSFORM_PACKAGES`) and tsconfig, not
 * the whole lockfile: keying on the lockfile emptied the cache on every
 * dependency change, and a cold cache loads every module two to three times
 * slower, which tests that import a large graph in their body felt as
 * timeouts. Key directories unused for a week are deleted. CI points
 * `VITEST_MODULE_CACHE_DIR` at a cache volume that persists across jobs and
 * branches. Sharing it needs Vitest 5.1 or later, which never caches a module
 * with `import.meta.glob` and retransforms one whose cached imports no longer
 * resolve to the same files.
 */
function moduleCachePath(): string {
  const root =
    process.env.VITEST_MODULE_CACHE_DIR ??
    fileURLToPath(new URL('./.cache/vitest-modules', import.meta.url));
  const versions = TRANSFORM_PACKAGES.map(
    (name) => `${name}@${installedVersion(name)}`
  ).join('\n');
  const key = createHash('sha256')
    .update(versions)
    .update(readFileSync(new URL('./tsconfig.json', import.meta.url)))
    .digest('hex')
    .slice(0, 16);
  const dir = join(root, key);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, '.last-used'), '');
  // Vitest clears the whole cache when the lockfile's hash differs from the
  // one in this file; without the file it records one and keeps the cache.
  // The key above already changes with the packages that matter.
  rmSync(join(dir, '_metadata.json'), { force: true });
  // A cold cache loads every module two to three times slower; the CI log
  // says which this run had.
  if (process.env.CI)
    console.log(
      `vitest module cache: key ${key}, ${readdirSync(dir).length - 1} entries`
    );
  for (const entry of readdirSync(root)) {
    if (entry === key) continue;
    const stale = join(root, entry);
    try {
      const lastUsed = statSync(join(stale, '.last-used')).mtimeMs;
      if (Date.now() - lastUsed > MODULE_CACHE_MAX_AGE_MS) {
        rmSync(stale, { recursive: true, force: true });
      }
    } catch {
      // Not a key directory, or another run removed it first.
    }
  }
  return dir;
}

const APP_INCLUDE = [
  'src/components/**/*.{test,spec}.{ts,tsx}',
  'src/features/**/*.{test,spec}.{ts,tsx}',
  'src/lib/analytics/**/*.{test,spec}.{ts,tsx}',
  'src/lib/constants/**/*.{test,spec}.{ts,tsx}',
  'src/lib/devtools/**/*.{test,spec}.{ts,tsx}',
  'src/lib/fullcalendar-solid/**/*.{test,spec}.{ts,tsx}',
  'src/lib/i18n/**/*.{test,spec}.{ts,tsx}',
  'src/lib/persistence/**/*.{test,spec}.{ts,tsx}',
  'src/lib/preferences/**/*.{test,spec}.{ts,tsx}',
  'src/lib/utils/**/*.{test,spec}.{ts,tsx}',
  'src/lib/workers/slack-import/**/*.{test,spec}.{ts,tsx}',
  'src/routes/**/*.{test,spec}.{ts,tsx}',
  'src/observability/**/*.{test,spec}.{ts,tsx}',
];

/**
 * App tests the `vmForks` pool can't run, kept on the default pool. They stub
 * `window`, `location` or `gtag`, which a VM context's window keeps
 * non-configurable as a browser does; compare objects made in Node's realm
 * with the window's; or load packages (FullCalendar's Preact) whose CommonJS
 * exports a VM context can't link by name. Fix a test before adding it here.
 */
const APP_DEFAULT_POOL = [
  'src/components/app/split-layout/tests/stacked-panes.test.ts',
  'src/features/auth/useSsoLogin.test.ts',
  'src/features/calendar-view/calendar-view.test.tsx',
  'src/features/calendar-view/components/EventJoinRequests.test.tsx',
  'src/features/calendar/components/CalendarGrid.test.tsx',
  'src/features/calendar/components/CalendarPagerContext.test.tsx',
  'src/features/crm/queries/pipeline-data.test.tsx',
  'src/features/tours/ViewTour.test.tsx',
  'src/lib/analytics/analytics.test.ts',
  'src/lib/fullcalendar-solid/FullCalendar.test.tsx',
  'src/lib/workers/slack-import/archive-reader.test.ts',
  'src/observability/reload.test.ts',
  'src/routes/BasePath.test.tsx',
];

/** App-shell and feature tests without a specialized environment. */
function appProject(
  name: string,
  { exclude = [], include = APP_INCLUDE, ...test }: TestProjectOptions
) {
  return {
    extends: './src/lib/core/vitest.config.ts',
    test: {
      environment: 'jsdom' as const,
      exclude: [
        ...configDefaults.exclude,
        'src/components/view-shell/**/*',
        'src/features/scheduling/**/*',
        'src/features/{theme,block-channel,block-call,block-pr,block-md,channel,notifications,block-email,email-message,email-thread,email-compose}/**/*',
        ...exclude,
      ],
      include,
      name,
      ...test,
    },
  };
}

const CHECKER_FILE = /\.checker\.test\.ts$/;

function isChecker(spec: TestSpecification): boolean {
  return CHECKER_FILE.test(spec.moduleId);
}

/**
 * Spreads model-checker files (`*.checker.test.ts`, a minute or two each)
 * across shards and starts them first. Vitest's own sharding splits files by
 * path hash, which put three of the handover checker's parts in one shard, and
 * its order runs files without a recorded duration largest first, which
 * started those small files last. Checker files are dealt round-robin in path
 * order; the rest shard as Vitest would.
 */
class CheckersFirstSequencer extends BaseSequencer {
  override async shard(files: TestSpecification[]) {
    const { shard } = this.ctx.config;
    if (!shard) return files;
    const checkers = files
      .filter(isChecker)
      .toSorted((a, b) => (a.moduleId < b.moduleId ? -1 : 1))
      .filter((_, position) => position % shard.count === shard.index - 1);
    const rest = await super.shard(files.filter((spec) => !isChecker(spec)));
    return [...checkers, ...rest];
  }

  override async sort(files: TestSpecification[]) {
    const sorted = await super.sort(files);
    return [
      ...sorted.filter(isChecker),
      ...sorted.filter((s) => !isChecker(s)),
    ];
  }
}

type TestProjectOptions = {
  exclude?: string[];
  include?: string[];
  pool?: 'forks' | 'vmForks';
  setupFiles?: string[];
};

export default defineConfig({
  plugins: [
    tsconfigPaths(),
    solidPlugin(),
    solidSvg({ defaultAsComponent: true }),
  ],
  resolve: {
    dedupe: ['solid-js'],
    alias: {
      '@solid-primitives/refs': fileURLToPath(
        new URL(
          '../../node_modules/@solid-primitives/refs/dist/index.js',
          import.meta.url
        )
      ),
      '@solid-primitives/transition-group': fileURLToPath(
        new URL(
          '../../node_modules/@solid-primitives/transition-group/dist/index.js',
          import.meta.url
        )
      ),
    },
  },
  test: {
    exclude: [...configDefaults.exclude],
    // Projects without their own path fall back to the root's.
    fsModuleCachePath: moduleCachePath(),
    // Vitest reads this from the root config only, and only VM pools use it.
    // A `vmForks` worker (the app project) keeps every file's context, so
    // Vitest replaces it once its JS heap passes this after a file. The
    // default, a share of system memory per worker, ran 32 GB CI runners out
    // of memory; at 512 MiB a worker peaks near a forked one's memory and
    // keeps most of the CPU it saves.
    vmMemoryLimit: '512MiB',
    sequence: { sequencer: CheckersFirstSequencer },
    projects: [
      {
        extends: './src/features/scheduling/vitest.config.ts',
        test: {
          include: ['src/features/scheduling/**/*.{test,spec}.{ts,tsx}'],
          name: 'scheduling',
        },
      },
      '../../packages/email-renderer/vitest.config.ts',
      '../../packages/collaboration/vitest.collab.config.ts',
      '../../packages/collaboration/vitest.transport.config.ts',
      '../../packages/machine/vitest.config.ts',
      {
        extends: false,
        test: {
          name: 'forms-editing-worker',
          environment: 'node',
          include: [
            '../../services/ai_editing_service/src/forms/**/*.test.ts',
            '../../services/ai_editing_service/src/endpoints/forms.test.ts',
          ],
        },
      },
      {
        // Core package tests
        extends: './src/lib/core/vitest.config.ts',
        test: {
          include: [
            'src/lib/core/**/*.{test,spec}.{ts,tsx}',
            'src/lib/split-router/**/*.{test,spec}.{ts,tsx}',
          ],
          name: 'core',
        },
      },
      {
        // Queries package tests
        extends: './src/lib/queries/vitest.config.ts',
        test: {
          include: ['src/lib/queries/**/*.{test,spec}.{ts,tsx}'],
          name: 'queries',
        },
      },
      {
        extends: false,
        // Resolve solid-js to its reactive browser build (the default
        // server-side build is inert), needed by the solid/ bindings.
        plugins: [
          tsconfigPaths(),
          solidPlugin(),
          sandboxedFrameBundleForTests(),
        ],
        ssr: {
          resolve: {
            conditions: ['browser', 'development'],
          },
        },
        test: {
          environment: 'jsdom',
          include: ['src/lib/graphql-cache/**/*.{test,spec}.{ts,tsx}'],
          name: 'graphql-cache',
        },
      },
      {
        extends: false,
        plugins: [
          tsconfigPaths(),
          solidPlugin(),
          sandboxedFrameBundleForTests(),
        ],
        ssr: {
          resolve: {
            conditions: ['browser', 'development'],
          },
        },
        test: {
          environment: 'jsdom',
          include: ['src/lib/urql-solid/**/*.{test,spec}.{ts,tsx}'],
          name: 'urql-solid',
        },
      },
      {
        extends: false,
        test: {
          include: ['scripts/**/*.{test,spec}.{ts,tsx}'],
          name: 'scripts',
        },
      },
      {
        // The coverage ledger of the email browser suite; the suite's own
        // tests are `*.spec.ts` and run under Playwright.
        extends: false,
        test: {
          include: ['tests/email-e2e/**/*.test.ts'],
          name: 'email-e2e-ledger',
        },
      },
      {
        extends: false,
        test: {
          environment: 'jsdom',
          globals: true,
          include: ['../../packages/lexical-core/**/*.{test,spec}.{ts,tsx}'],
          name: 'lexical-core',
        },
      },
      {
        extends: false,
        plugins: [tsconfigPaths(), sandboxedFrameBundleForTests()],
        test: {
          environment: 'jsdom',
          globals: true,
          include: ['src/features/theme/**/*.{test,spec}.{ts,tsx}'],
          name: 'theme',
        },
      },
      {
        extends: './src/lib/core/vitest.config.ts',
        test: {
          include: ['src/features/block-channel/**/*.{test,spec}.{ts,tsx}'],
          name: 'block-channel',
        },
      },
      {
        extends: './src/lib/core/vitest.config.ts',
        test: {
          include: ['src/features/block-call/**/*.{test,spec}.{ts,tsx}'],
          name: 'block-call',
        },
      },
      {
        extends: './src/lib/core/vitest.config.ts',
        test: {
          include: ['src/features/block-pr/**/*.{test,spec}.{ts,tsx}'],
          name: 'block-pr',
        },
      },
      {
        extends: './src/lib/core/vitest.config.ts',
        test: {
          include: ['src/features/block-md/**/*.{test,spec}.{ts,tsx}'],
          name: 'block-md',
        },
      },
      {
        extends: './src/lib/core/vitest.config.ts',
        test: {
          include: ['src/features/channel/**/*.{test,spec}.{ts,tsx}'],
          name: 'channel',
        },
      },
      {
        extends: './src/features/notifications/vitest.config.ts',
        test: {
          include: ['src/features/notifications/**/*.{test,spec}.{ts,tsx}'],
          name: 'notifications',
        },
      },
      {
        extends: './src/lib/core/vitest.config.ts',
        test: {
          environment: 'jsdom',
          include: [
            'src/features/{block-email,email-message,email-thread,email-compose}/**/*.{test,spec}.{ts,tsx}',
          ],
          name: 'email',
        },
      },
      {
        extends: './src/lib/core/vitest.config.ts',
        test: {
          include: ['src/lib/service-clients/**/*.{test,spec}.{ts,tsx}'],
          name: 'service-clients',
        },
      },
      {
        extends: './src/lib/core/vitest.config.ts',
        test: {
          include: ['src/lib/tauri/**/*.{test,spec}.{ts,tsx}'],
          name: 'tauri',
        },
      },
      {
        // Keep transition primitives on the same browser runtime as their callers.
        // Optimizing the CommonJS entry otherwise bundles a second Solid instance.
        extends: './src/lib/core/vitest.config.ts',
        resolve: {
          alias: {
            'solid-transition-group': fileURLToPath(
              new URL(
                '../../node_modules/solid-transition-group/dist/index.js',
                import.meta.url
              )
            ),
          },
        },
        ssr: {
          resolve: { conditions: ['browser', 'development'] },
        },
        test: {
          deps: { optimizer: { client: { enabled: false } } },
          include: ['src/components/view-shell/**/*.{test,spec}.{ts,tsx}'],
          name: 'view-shell',
        },
      },
      appProject('app', {
        // Each file gets a fresh jsdom window in a VM context instead of a
        // fresh process, which halves the project's wall and CPU time.
        pool: 'vmForks',
        setupFiles: ['./src/test-vm-globals.ts'],
        exclude: APP_DEFAULT_POOL,
      }),
      appProject('app-default-pool', { include: APP_DEFAULT_POOL }),
    ],
  },
});
