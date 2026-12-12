// flagPig's HTTP API and dashboard. JSON in and out, CORS open to any origin.
// Flips (`PUT /api/flags/<key>`, `.../reset`, `/api/overrides/clear`) change
// the served overrides only; `POST /api/overrides/save` writes them to the
// overrides file.

import type { Store } from './store';

export type ServerOptions = {
  store: Store;
  dashboard: string;
  /** SDK symbols annotated with `@experimental <flag>`, keyed by flag name. */
  sdkExperimental?: Readonly<Record<string, readonly string[]>>;
};

const CORS = {
  'Access-Control-Allow-Origin': '*',
  'Access-Control-Allow-Methods': 'GET, PUT, POST, OPTIONS',
  'Access-Control-Allow-Headers': 'Content-Type',
};

function json(body: unknown, status = 200): Response {
  return Response.json(body, { status, headers: CORS });
}

async function readBody(request: Request): Promise<Record<string, unknown> | undefined> {
  try {
    const body = await request.json();
    return typeof body === 'object' && body !== null ? body : undefined;
  } catch {
    return undefined;
  }
}

/** The overrides file and whether the served overrides differ from it. */
function overrides(store: Store) {
  const error = store.error();
  const warning = store.warning();
  return {
    file: store.path,
    overrides: store.overrides(),
    unsaved: store.unsaved(),
    ...(error ? { error } : {}),
    ...(warning ? { warning } : {}),
  };
}

/** What `flagpig status` shows. */
function status(store: Store) {
  const flags = Object.values(store.flags());
  const bySource: Record<string, number> = {};
  for (const flag of flags) bySource[flag.source] = (bySource[flag.source] ?? 0) + 1;
  const { file, unsaved, error, warning } = overrides(store);
  return {
    ok: true,
    flags: flags.length,
    on: flags.filter((flag) => flag.enabled).length,
    bySource,
    file,
    unsaved,
    ...(error ? { error } : {}),
    ...(warning ? { warning } : {}),
  };
}

/** `POST /api/overrides/<action>`: every override at once. */
const OVERRIDE_ACTIONS: Record<string, (store: Store) => void> = {
  save: (store) => store.save(),
  clear: (store) => store.clear(),
  revert: (store) => store.revert(),
};

export function createHandler(options: ServerOptions): (request: Request) => Promise<Response> {
  const { store } = options;
  return async (request) => {
    const url = new URL(request.url);
    const path = url.pathname;
    const method = request.method;
    if (method === 'OPTIONS') return new Response(null, { status: 204, headers: CORS });

    if (path === '/' && method === 'GET') {
      return new Response(options.dashboard, {
        headers: { 'Content-Type': 'text/html; charset=utf-8' },
      });
    }
    if (path === '/healthz' && method === 'GET') return json({ ok: true });

    if (path === '/api/flags' && method === 'GET') {
      // `?detail=1` (the dashboard, the CLI, the web app's devtools) adds
      // each flag's source, declared `local` value, description and saved
      // override, any SDK `@experimental` symbols referencing it, and the
      // overrides file's state.
      if (url.searchParams.get('detail') !== '1') {
        return json({
          flags: Object.fromEntries(Object.entries(store.flags()).map(([key, flag]) => [key, flag.enabled])),
        });
      }
      const flags = Object.fromEntries(
        Object.entries(store.flags()).map(([key, flag]) => {
          const { local, description } = store.declared[key];
          const saved = store.savedValue(key);
          const sdk = options.sdkExperimental?.[key];
          return [
            key,
            {
              ...flag,
              local,
              description,
              ...(saved === undefined ? {} : { saved }),
              ...(sdk?.length ? { sdkExperimental: [...sdk] } : {}),
            },
          ];
        })
      );
      return json({ flags, ...overrides(store) });
    }

    if (path === '/api/status' && method === 'GET') return json(status(store));
    if (path === '/api/overrides' && method === 'GET') return json(overrides(store));

    // `/api/overrides/save|clear|revert`: every override at once.
    const bulk = path.match(/^\/api\/overrides\/([a-z]+)$/);
    if (bulk && method === 'POST' && Object.hasOwn(OVERRIDE_ACTIONS, bulk[1])) {
      try {
        OVERRIDE_ACTIONS[bulk[1]](store);
      } catch (error) {
        return json({ error: `could not ${bulk[1]} the overrides: ${(error as Error).message}` }, 500);
      }
      return json(overrides(store));
    }

    // `/api/flags/<key>` and `/api/flags/<key>/reset`: declared flags only.
    const route = path.match(/^\/api\/flags\/([^/]+)(\/reset)?$/);
    if (route) {
      let key: string;
      try {
        key = decodeURIComponent(route[1]);
      } catch {
        return json({ error: `invalid flag key: ${route[1]}` }, 400);
      }
      const undeclared = () =>
        json({ key, error: `${key} is not declared in feature-flags.json; flagPig serves declared flags only` }, 404);
      if (route[2]) {
        if (method !== 'POST') return json({ error: `no route for ${method} ${path}` }, 404);
        if (!store.get(key)) return undeclared();
        return json({ key, ...store.unset(key) });
      }
      if (method === 'GET') {
        const flag = store.get(key);
        return flag ? json({ key, enabled: flag.enabled }) : undeclared();
      }
      if (method === 'PUT') {
        if (!store.get(key)) return undeclared();
        const enabled = (await readBody(request))?.enabled;
        if (typeof enabled !== 'boolean') {
          return json({ error: 'body must be {"enabled": true|false}' }, 400);
        }
        return json({ key, ...store.set(key, enabled) });
      }
    }

    return json({ error: `no route for ${method} ${path}` }, 404);
  };
}
