// End-to-end check of Connect through Macro dev: for each live app, Macro
// records the user's Connect grant and Macro's own agent calls one read tool
// through it. connect/docs/testing.md "Macro end to end" has the how and the why.
//
//   export MACRO_E2E_API_KEY=...   # a Macro dev user API key; never on a command line
//   bun connect/tooling/macro-e2e.ts [--app <id> ...] [--json] [--route-only]
//   bun connect/tooling/macro-e2e.ts --expect pipedream [--app <id> ...]   # after a rollback
//
// Dev only. It never prints the key, a connect link, or anything a vendor wrote.

import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

export type App = {
  id: string;
  name: string;
  live: boolean;
  slugs: string[];
};

export type ReadTool = { tool: string; args: Record<string, unknown> };

export type Verdict = {
  e2e: 'macro-connect';
  nonce: string;
  app: string | null;
  tools: number | null;
  read: string | null;
  isError: boolean | null;
  error: string | null;
};

export type Outcome = 'pass' | 'fail' | 'skip';

export type Route = 'connect' | 'pipedream';

export type AppReport = {
  app: string;
  result: Outcome;
  reason: string;
  read: string | null;
};

// The repository root: Connect's tooling lives in connect/tooling.
const repoRoot = join(import.meta.dir, '..', '..');
const DEV_GATEWAY = 'https://dev-gateway.macro.com';

/** The registry's apps: id, name, whether live, and Macro's slugs for it. */
export function registryApps(root = repoRoot): App[] {
  const dir = join(root, 'crates', 'connect_registry', 'apps');
  return readdirSync(dir)
    .sort()
    .flatMap((id) => {
      let toml: string;
      try {
        toml = readFileSync(join(dir, id, 'app.toml'), 'utf8');
      } catch {
        return [];
      }
      const top = toml.split(/^\[/m)[0] ?? '';
      const field = (key: string) =>
        top.match(new RegExp(`^${key}\\s*=\\s*"([^"]*)"`, 'm'))?.[1];
      const slugs = top.match(/^pipedream_app_slugs\s*=\s*\[([^\]]*)\]/m)?.[1];
      return [
        {
          id,
          name: field('name') ?? id,
          live: field('status') === 'live',
          slugs: [...(slugs ?? '').matchAll(/"([^"]+)"/g)].map((m) => m[1]),
        },
      ];
    });
}

/** The live check's read-tool table, read from its source so there is one. */
export function readTools(root = repoRoot): Map<string, ReadTool> {
  const source = readFileSync(
    join(root, 'crates', 'connect_integration', 'src', 'live.rs'),
    'utf8',
  );
  const table = source.slice(
    source.indexOf('const READ_TOOLS'),
    source.indexOf('READ_TOOLS.iter()'),
  );
  const entry =
    /read\(\s*"([^"]+)",\s*"([^"]+)",\s*(?:r#"(.*?)"#|"((?:[^"\\]|\\.)*)")\s*,?\s*\)/gs;
  const tools = new Map<string, ReadTool>();
  for (const [, app, tool, raw, plain] of table.matchAll(entry)) {
    tools.set(app, { tool, args: JSON.parse(raw ?? plain ?? '{}') });
  }
  return tools;
}

/** The code Macro's agent is asked to run: one read through the app, and a
 * verdict that carries counts and flags only, never what the vendor said. */
export function probeSource(
  keys: string[],
  read: ReadTool | undefined,
  nonce: string,
): string {
  const want = JSON.stringify({
    keys,
    tool: read?.tool ?? null,
    args: read?.args ?? {},
    nonce,
  });
  // Macro type-checks a program strictly before it runs (code_execution's
  // README, "Type checking before a run"), so everything here is typed.
  // Macro's ConnectedTool carries no MCP annotations: the read tools are the
  // live check's, which are reads.
  return `type Want = {keys: string[]; tool: string | null; args: Record<string, unknown>; nonce: string};
type Out = {e2e: 'macro-connect'; nonce: string; app: string | null; tools: number | null; read: string | null; isError: boolean | null; error: string | null};
export async function main({macro, execution}: CodeContext) {
  const want: Want = ${want};
  const out: Out = {e2e: 'macro-connect', nonce: want.nonce, app: null, tools: null, read: null, isError: null, error: null};
  const apps = await macro.connectedApps.list(execution);
  const app = apps.find((a: {key: string}) => want.keys.includes(a.key));
  if (!app) { out.error = 'not_connected'; return {data: out}; }
  out.app = app.key;
  const tools = await app.tools();
  out.tools = tools.length;
  const tool = want.tool ? tools.find((t: {name: string}) => t.name === want.tool) : undefined;
  if (!tool) { out.read = 'tools/list'; return {data: out}; }
  const result = await tool.call(want.args);
  out.read = tool.name;
  out.isError = result.isError === true;
  return {data: out};
}`;
}

export function prompt(name: string, source: string): string {
  return [
    `This is an automated check of my ${name} connection.`,
    'Run the code below with ExecuteCode exactly once, unchanged, acting as the requester.',
    'Call no other tool. Then answer with the single word: done.',
    '',
    '```js',
    source,
    '```',
  ].join('\n');
}

function walk(value: unknown, visit: (o: Record<string, unknown>) => void) {
  if (Array.isArray(value)) for (const v of value) walk(v, visit);
  else if (value && typeof value === 'object') {
    visit(value as Record<string, unknown>);
    for (const v of Object.values(value)) walk(v, visit);
  }
}

/** What the folded session log says about our probe: its verdict, a failed
 * run of it, or nothing yet. */
export function verdictIn(
  log: unknown,
  nonce: string,
): { verdict: Verdict } | { failed: string } | null {
  let found: { verdict: Verdict } | { failed: string } | null = null;
  walk(log, (part) => {
    if (part.kind !== 'tool_use' || found) return;
    const detail = (part.detail ?? {}) as Record<string, unknown>;
    const input = JSON.stringify(detail.input ?? '');
    if (!input.includes(nonce)) return;
    const output = (detail.output ?? {}) as Record<string, unknown>;
    const data = (output.result as Record<string, unknown> | undefined)?.data;
    if (
      data &&
      typeof data === 'object' &&
      (data as Verdict).e2e === 'macro-connect' &&
      (data as Verdict).nonce === nonce
    ) {
      found = { verdict: data as Verdict };
    } else if (
      typeof output.error === 'string' &&
      output.error.includes("doesn't type-check")
    ) {
      found = { failed: "Macro refused the probe: it doesn't type-check" };
    } else if (part.status === 'failed' || output.status === 'failed') {
      found = { failed: 'the agent ran the check and it failed' };
    } else if (part.status === 'completed') {
      found = { failed: 'the check ran but returned no verdict' };
    }
  });
  return found;
}

export function judge(app: string, verdict: Verdict): AppReport {
  const fail = (reason: string): AppReport => ({
    app,
    result: 'fail',
    reason,
    read: null,
  });
  if (verdict.error === 'not_connected')
    return fail("Macro's agent does not see the app as connected");
  if (verdict.error) return fail('the check reported an error');
  if (verdict.read === 'tools/list')
    return {
      app,
      result: 'pass',
      reason: `${verdict.tools} tools, tools/list counts as the read`,
      read: 'tools/list',
    };
  if (verdict.isError) return fail(`${verdict.read} answered isError`);
  return {
    app,
    result: 'pass',
    reason: `${verdict.tools} tools, ${verdict.read} ok`,
    read: verdict.read,
  };
}

export function text(reports: AppReport[]): string {
  const count = (o: Outcome) => reports.filter((r) => r.result === o).length;
  return [
    ...reports.map((r) => `${r.result.toUpperCase()} ${r.app}: ${r.reason}`),
    `SUMMARY pass=${count('pass')} fail=${count('fail')} skip=${count('skip')}`,
  ].join('\n');
}

// Everything below talks to Macro dev.

type Connection = { app_slug: string; enabled: boolean; provider: string };

class Macro {
  constructor(
    private readonly gateway: string,
    private readonly key: string,
  ) {}

  async call(
    method: string,
    path: string,
    body?: unknown,
  ): Promise<{ status: number; json: unknown }> {
    const response = await fetch(`${this.gateway}${path}`, {
      method,
      headers: {
        'x-macro-user-api-key': this.key,
        ...(body === undefined ? {} : { 'content-type': 'application/json' }),
      },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(60_000),
    });
    let json: unknown = null;
    try {
      json = await response.json();
    } catch {}
    return { status: response.status, json };
  }

  async connections(): Promise<Connection[]> {
    const { status, json } = await this.call(
      'GET',
      '/cognition/pipedream/mcp/connections',
    );
    if (status !== 200) throw new Error(`connections answered ${status}`);
    return json as Connection[];
  }

  /** Which side Macro routes this user to for an app: its token endpoint
   * answers with the provider. `null` when Macro has no such app. */
  async route(slug: string): Promise<string | null> {
    const { status, json } = await this.call(
      'POST',
      '/cognition/pipedream/mcp/token',
      { app_slug: slug },
    );
    if (status === 404) return null;
    if (status !== 200) throw new Error(`token answered ${status}`);
    return (json as { provider: string }).provider;
  }

  /** Has Macro record a grant Connect already holds. False: no grant. */
  async complete(slug: string): Promise<boolean> {
    const { status } = await this.call(
      'POST',
      '/cognition/pipedream/mcp/connect/complete',
      { app_slug: slug },
    );
    if (status === 404) return false;
    if (status !== 200) throw new Error(`connect/complete answered ${status}`);
    return true;
  }

  async ask(text: string): Promise<string> {
    const { status, json } = await this.call(
      'POST',
      '/agent-harness/agent-sessions',
      { prompt: text },
    );
    if (status !== 201 && status !== 200)
      throw new Error(`agent session answered ${status}`);
    return (json as { session: { id: string } }).session.id;
  }

  async log(session: string): Promise<unknown> {
    const { status, json } = await this.call(
      'GET',
      `/agent-harness/agent-sessions/${session}/log/folded`,
    );
    if (status !== 200) throw new Error(`session log answered ${status}`);
    return json;
  }
}

async function checkApp(
  macro: Macro,
  app: App,
  read: ReadTool | undefined,
  connected: Connection[],
  waitMs: number,
  expect: Route,
): Promise<AppReport> {
  const skip = (reason: string): AppReport => ({
    app: app.id,
    result: 'skip',
    reason,
    read: null,
  });
  try {
    if (app.slugs.length === 0)
      return skip('the registry has no Macro slug for it');
    const row = connected.find((c) => app.slugs.includes(c.app_slug));
    if (row && row.provider !== expect)
      return {
        app: app.id,
        result: 'fail',
        reason: `Macro serves it through ${row.provider}, not ${expect}`,
        read: null,
      };
    if (row && !row.enabled) return skip('connected in Macro but switched off');
    if (!row && expect === 'pipedream')
      return skip('no Pipedream connection for this user');
    if (!row) {
      let recorded = false;
      for (const slug of app.slugs) {
        if ((await macro.route(slug)) !== 'connect') continue;
        if (await macro.complete(slug)) {
          recorded = true;
          break;
        }
      }
      if (!recorded)
        return skip('no connection: this user has not consented in Macro dev');
    }
    const nonce = `e2e${crypto.randomUUID().replaceAll('-', '')}`;
    const session = await macro.ask(
      prompt(app.name, probeSource(app.slugs, read, nonce)),
    );
    const deadline = Date.now() + waitMs;
    while (Date.now() < deadline) {
      await Bun.sleep(4000);
      const found = verdictIn(await macro.log(session), nonce);
      if (!found) continue;
      if ('failed' in found)
        return {
          app: app.id,
          result: 'fail',
          reason: found.failed,
          read: null,
        };
      return judge(app.id, found.verdict);
    }
    return {
      app: app.id,
      result: 'fail',
      reason: `Macro's agent made no call in ${waitMs / 1000} s`,
      read: null,
    };
  } catch (error) {
    return {
      app: app.id,
      result: 'fail',
      reason: String((error as Error).message ?? error).slice(0, 200),
      read: null,
    };
  }
}

async function main() {
  const args = process.argv.slice(2);
  const only: string[] = [];
  let json = false;
  let routeOnly = false;
  let gateway = DEV_GATEWAY;
  let waitMs = 240_000;
  let parallel = 4;
  let expect: Route = 'connect';
  for (let i = 0; i < args.length; i++) {
    const arg = args[i];
    if (arg === '--app') only.push(args[++i] ?? '');
    else if (arg === '--json') json = true;
    else if (arg === '--route-only') routeOnly = true;
    else if (arg === '--expect') {
      const value = args[++i];
      if (value !== 'connect' && value !== 'pipedream')
        throw new Error('--expect takes connect or pipedream');
      expect = value;
    } else if (arg === '--gateway') gateway = args[++i] ?? '';
    else if (arg === '--wait-secs') waitMs = Number(args[++i]) * 1000;
    else if (arg === '--parallel') parallel = Number(args[++i]);
    else throw new Error(`unknown argument ${arg}`);
  }
  const host = new URL(gateway).hostname;
  if (gateway !== DEV_GATEWAY && host !== 'localhost' && host !== '127.0.0.1')
    throw new Error('dev only: this never runs against another Macro');
  const key = process.env.MACRO_E2E_API_KEY;
  if (!key) throw new Error('set MACRO_E2E_API_KEY (a Macro dev user API key)');

  const checkedAt = new Date().toISOString();
  const macro = new Macro(gateway, key);
  const connected = await macro.connections();
  // Linear is in both catalogs, so its route says which side this user is on.
  const route = await macro.route('linear');
  const rows = (provider: string) =>
    connected.filter((c) => c.provider === provider).length;
  const routeLine = `ROUTE ${route ?? 'unknown'}: Macro lists ${rows('connect')} Connect and ${rows('pipedream')} Pipedream connections for this user`;

  if (routeOnly) {
    console.log(
      json
        ? JSON.stringify({
            route,
            connect: rows('connect'),
            pipedream: rows('pipedream'),
          })
        : routeLine,
    );
    return;
  }
  if (route !== expect)
    throw new Error(
      `${routeLine}. Expected ${expect}: the macro-connect flag decides, and Macro caches its answer for a minute`,
    );

  const tools = readTools();
  const apps = registryApps().filter((app) =>
    only.length ? only.includes(app.id) : app.live,
  );
  const unknown = only.filter((id) => !apps.some((app) => app.id === id));
  if (unknown.length) throw new Error(`not in the registry: ${unknown}`);

  const reports: AppReport[] = new Array(apps.length);
  let next = 0;
  await Promise.all(
    Array.from({ length: Math.max(1, parallel) }, async () => {
      while (next < apps.length) {
        const i = next++;
        reports[i] = await checkApp(
          macro,
          apps[i],
          tools.get(apps[i].id),
          connected,
          waitMs,
          expect,
        );
        if (!json) console.error(`.. ${apps[i].id}: ${reports[i].result}`);
      }
    }),
  );

  const count = (o: Outcome) => reports.filter((r) => r.result === o).length;
  if (json)
    console.log(
      JSON.stringify(
        {
          gateway,
          route,
          checked_at: checkedAt,
          apps: reports,
          pass: count('pass'),
          fail: count('fail'),
          skip: count('skip'),
        },
        null,
        2,
      ),
    );
  else console.log(`${routeLine}\n${text(reports)}`);
  process.exit(count('fail') > 0 ? 1 : 0);
}

if (import.meta.main) {
  main().catch((error) => {
    console.error(`macro-e2e: ${(error as Error).message}`);
    process.exit(2);
  });
}
