import type { IncomingMessage, ServerResponse } from 'node:http';
import type { Page } from '@playwright/test';
import type { Plugin } from 'vite';

/**
 * Remote flags a development build used to turn on at build time, before
 * flags came only from the flag source. Browser suites without a stack serve
 * them from a fake flagPig so their fixtures keep the features they test.
 */
export const DEVELOPMENT_FLAGS = [
  'enable-entity-appearance',
  'enable-desktop-tabs',
  'enable-agent-teammates',
  'enable-teammate-people',
  'enable-composer-auto-mode',
  'enable-conversation-defaults',
  'enable-tasks-reviews',
  'enable-docx-editor',
  'enable-task-start-date',
  'enable-time-tracking',
  'enable-task-templates',
  'enable-project-templates',
  'enable-email-wide-search',
  'enable-email-focus',
  'enable-email-draft-reply',
  'enable-history-component',
  'enable-microsoft-signup',
  'enable-search-operators',
  'enable-inbox-notified-sort',
  'enable-graphql-calendar',
  'enable-streamed-cache-sync',
  'enable-calendar-search-ui',
  'enable-calendar-team-ooo',
  'enable-calendar-tasks',
  'enable-calendar-team-sharing',
  'enable-calendar-guest-invites',
  'enable-calendar-time-zone-setting',
  'enable-tag-team-sharing',
  'enable-chat-sidebar-sections',
  'enable-channel-notification-settings',
  'enable-agent-session-notification-settings',
  'enable-channel-notification-gutter',
  'enable-channel-threads-preview',
  'enable-entity-activity-section',
  'enable-agent-session-activity',
  'enable-activity-feed',
  'enable-agent-updates',
  'enable-universal-input',
  'enable-cursor-agents',
  'enable-routine-suggestions',
  'enable-routine-background-drafts',
  'enable-suggestions',
  'enable-task-date-triggers',
  'enable-recent-view',
  'enable-pptx-editor',
  'enable-fig-viewer',
  'enable-slides',
  'enable-whole-day-dates',
];

/** Remote flags that were on only where `LOCAL_ONLY` held (a dev server with HMR). */
export const LOCAL_ONLY_FLAGS = [
  'enable-gantt',
  'enable-drive-redesign',
  'enable-agent-notifications',
  'enable-passwords-v1',
];

type Flags = Record<string, boolean>;

/** The app's `FLAGPIG_STORAGE_KEY`: the flagPig source starts from it. */
const STORAGE_KEY = 'macro:flagpig-flags';

/**
 * Puts `flags` where the flagPig source looks first, unless a spec already
 * put its own there (`routeFlagPig`), so the app boots with its flags rather
 * than waiting for the first fetch: code that decides once at boot (the
 * browser cache) sees them.
 */
function seedScript(flags: Flags): string {
  const answer = JSON.stringify(JSON.stringify({ flags }));
  return `try { if (!localStorage.getItem('${STORAGE_KEY}')) localStorage.setItem('${STORAGE_KEY}', ${answer}); } catch {}`;
}

/**
 * What a suite's fake flagPig serves: `DEVELOPMENT_FLAGS` (and
 * `LOCAL_ONLY_FLAGS` for a dev server with HMR), which reproduces the
 * defaults the suites were built with, then the suite's own `flags`.
 */
export function suiteFlags(flags: Flags, localOnly: boolean): Flags {
  return Object.fromEntries([
    ...DEVELOPMENT_FLAGS.map((key) => [key, true]),
    ...(localOnly ? LOCAL_ONLY_FLAGS : []).map((key) => [key, true]),
    ...Object.entries(flags),
  ]);
}

/**
 * flagPig's read API over a fixed flag set, for a request path with or
 * without the proxy's `/flagpig` prefix: `GET /api/flags`, and
 * `GET /api/flags/:key` answering 404 (off) for a key it doesn't hold.
 * `undefined` for any other path.
 */
export function flagPigAnswer(
  path: string,
  flags: Flags
): { status: number; body: unknown } | undefined {
  const route = path.replace(/^\/flagpig/, '');
  if (route === '/api/flags') {
    return { status: 200, body: { flags } };
  }

  const encoded = route.match(/^\/api\/flags\/([^/]+)$/)?.[1];
  if (encoded === undefined) return undefined;
  const key = decodeURIComponent(encoded);
  const enabled = Object.hasOwn(flags, key) ? flags[key] : undefined;
  return {
    status: enabled === undefined ? 404 : 200,
    body: { key, enabled: enabled ?? false },
  };
}

/**
 * A Vite plugin standing in for the stack's flagPig: it builds the app with
 * `VITE_FEATURE_FLAGS_SOURCE=flagpig` and serves `suiteFlags(flags)`
 * (with `LOCAL_ONLY_FLAGS` on a dev server with HMR). A suite whose services all go through the same-origin proxy
 * (`VITE_LOCAL_SERVERS=ALL`) finds it at `/flagpig`; any other is pointed at
 * this server's own port. A spec that needs other flags for one page uses
 * `routeFlagPig`.
 */
export function fakeFlagPig(flags: Flags = {}): Plugin {
  let answer: Flags = {};
  const middleware = (
    request: IncomingMessage,
    response: ServerResponse,
    next: () => void
  ) => {
    const served = flagPigAnswer(request.url?.split('?')[0] ?? '', answer);
    if (!served) {
      next();
      return;
    }
    response.writeHead(served.status, {
      'Content-Type': 'application/json',
      'Access-Control-Allow-Origin': '*',
    });
    response.end(JSON.stringify(served.body));
  };

  return {
    name: 'fake-flagpig',
    config(config, { command, isPreview }) {
      const hmr =
        command === 'serve' && !isPreview && config.server?.hmr !== false;
      answer = suiteFlags(flags, hmr);

      // Read by Vite's env loading, which runs after config hooks.
      process.env.VITE_FEATURE_FLAGS_SOURCE = 'flagpig';
      const servers = process.env.VITE_LOCAL_SERVERS;
      if (servers === 'ALL') return;
      const port = config.server?.port ?? config.preview?.port;
      if (port === undefined) {
        throw new Error('fakeFlagPig needs the server port in the config');
      }
      const entry = `flagpig:${port}`;
      process.env.VITE_LOCAL_SERVERS = servers ? `${servers},${entry}` : entry;
    },
    configureServer: (server) => {
      server.middlewares.use(middleware);
    },
    configurePreviewServer: (server) => {
      server.middlewares.use(middleware);
    },
    transformIndexHtml: () => [
      { tag: 'script', children: seedScript(answer), injectTo: 'head-prepend' },
    ],
  };
}

/**
 * Changes flags for this page only, on top of what the suite's fake flagPig
 * serves (or instead of it with `only`), for a spec that tests a flag's other
 * side. For suites on the same-origin proxy (`/flagpig`). Call after the
 * spec's own catch-all routes (the last route added answers first) and before
 * `page.goto`.
 */
export async function routeFlagPig(
  page: Page,
  overrides: Flags,
  options: { only?: boolean } = {}
): Promise<void> {
  const served: Flags = options.only
    ? {}
    : (await (await page.request.get('/flagpig/api/flags')).json()).flags;
  const flags = { ...served, ...overrides };

  await page.addInitScript(
    ([key, answer]) => localStorage.setItem(key, answer),
    [STORAGE_KEY, JSON.stringify({ flags })] as const
  );
  await page.route(/\/flagpig\/api\/flags(\?.*)?$/, (route) =>
    route.fulfill({ json: { flags } })
  );
}
