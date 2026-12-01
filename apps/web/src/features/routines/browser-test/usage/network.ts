import type { Page, Route } from '@playwright/test';
import {
  billingSummary,
  createdRoutines,
  history,
  listedRoutines,
  routinesUsage,
  runUsage,
  usageSummary,
  vendorRoutine,
} from './data';

/** An unsigned token that never expires, as `/jwt/macro_api_token` answers. */
function fakeToken() {
  const part = (value: object) =>
    Buffer.from(JSON.stringify(value)).toString('base64url');
  return `${part({ alg: 'none', typ: 'JWT' })}.${part({ exp: 4_102_444_800 })}.`;
}

const LOCAL_HOSTS = new Set(['localhost', '127.0.0.1']);

export type ServiceLog = { method: string; path: string }[];

/**
 * Answers every request that leaves the page's own origin from `data.ts`,
 * shaped as the services answer, and refuses anything else with a 404, so the
 * page never reaches a real backend. Returns the service calls it answered.
 */
export async function answerServices(page: Page): Promise<ServiceLog> {
  const log: ServiceLog = [];
  const now = Date.now();
  const json = (route: Route, body: unknown, status = 200) =>
    route.fulfill({
      status,
      contentType: 'application/json',
      body: JSON.stringify(body),
    });
  await page.route('**/*', async (route) => {
    try {
      return await answer(route);
    } catch (error) {
      console.log('ROUTE FAILED', route.request().url(), error);
      return json(route, { message: String(error) }, 500);
    }
  });
  async function answer(route: Route) {
    const request = route.request();
    const url = new URL(request.url());
    if (LOCAL_HOSTS.has(url.hostname)) return route.fallback();
    const method = request.method();
    const path = url.pathname;
    log.push({ method, path: `${path}${url.search}` });
    const body = () => request.postDataJSON() as Record<string, unknown>;
    if (path.endsWith('/jwt/macro_api_token'))
      return json(route, { macro_api_token: fakeToken() });
    if (path.endsWith('/ai-billing/summary'))
      return json(route, billingSummary(now));
    const action = /\/scheduled-actions(?:\/(.*))?$/.exec(path);
    if (!action) return json(route, { message: 'Not found' }, 404);
    const rest = action[1] ?? '';
    if (rest === '') {
      const parent = url.searchParams.get('parent');
      if (parent)
        return json(
          route,
          createdRoutines(now).filter(
            (each) => each.sub_routine?.parent_id === parent
          )
        );
      const top = listedRoutines(now);
      return json(
        route,
        url.searchParams.get('include_children') === 'true'
          ? [...top, ...createdRoutines(now)]
          : top
      );
    }
    if (rest === 'usage' && method === 'POST') {
      const { routines, since } = body() as {
        routines: string[];
        since: string;
      };
      return json(route, routinesUsage(routines, since));
    }
    const [id, ...sub] = rest.split('/');
    const tail = sub.join('/');
    if (tail === 'runs/usage')
      return json(route, runUsage((body() as { runs: string[] }).runs));
    if (tail === 'usage')
      return json(
        route,
        usageSummary(
          now,
          url.searchParams.get('from'),
          url.searchParams.get('to')
        )
      );
    if (tail === 'history') return json(route, history(now));
    if (tail === 'code-upgrades' || tail === 'unusable-items')
      return json(route, []);
    if (tail === '') {
      const routine = [vendorRoutine(now), ...createdRoutines(now)].find(
        (each) => each.id === id
      );
      if (!routine) return json(route, { message: 'Not found' }, 404);
      // Saves answer with the routine as saved.
      return json(
        route,
        method === 'GET' ? routine : { ...routine, ...body() }
      );
    }
    return json(route, { message: 'Not found' }, 404);
  }
  return log;
}
