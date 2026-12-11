// flagPig's HTTP API and dashboard. JSON in and out, CORS open to any origin.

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

/** What `flagpig status` shows. */
function status(store: Store) {
  const flags = Object.values(store.flags());
  const bySource: Record<string, number> = {};
  for (const flag of flags) bySource[flag.source] = (bySource[flag.source] ?? 0) + 1;
  return {
    ok: true,
    flags: flags.length,
    on: flags.filter((flag) => flag.enabled).length,
    bySource,
  };
}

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
      // `?detail=1` (the dashboard, the CLI) adds each flag's source, local
      // value, description, and any SDK `@experimental` symbols referencing it.
      const detail = url.searchParams.get('detail') === '1';
      const flags = Object.fromEntries(
        Object.entries(store.flags()).map(([key, flag]) => {
          const { local, description } = store.declared[key];
          const sdk = options.sdkExperimental?.[key];
          return [
            key,
            detail
              ? {
                  ...flag,
                  local,
                  description,
                  ...(sdk?.length ? { sdkExperimental: [...sdk] } : {}),
                }
              : flag.enabled,
          ];
        })
      );
      return json({ flags });
    }

    if (path === '/api/status' && method === 'GET') return json(status(store));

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
