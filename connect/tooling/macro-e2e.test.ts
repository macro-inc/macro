import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  judge,
  probeSource,
  readTools,
  registryApps,
  text,
  type Verdict,
  verdictIn,
} from './macro-e2e.ts';

const nonce = 'e2e0123456789abcdef';

const verdict = (over: Partial<Verdict> = {}): Verdict => ({
  e2e: 'macro-connect',
  nonce,
  app: 'linear',
  tools: 70,
  read: 'list_teams',
  isError: false,
  error: null,
  ...over,
});

// The shape Macro's folded session log gave on dev, 2026-11-12.
const log = (part: Record<string, unknown>) => ({
  bot: null,
  messages: [
    { key: '0:user', parts: [{ kind: 'text', text: `run ${nonce}` }] },
    { key: '0:agent', parts: [{ kind: 'text', text: 'On it.' }, part] },
  ],
});

const toolUse = (status: string, output: unknown, source = nonce) => ({
  kind: 'tool_use',
  name: { kind: 'mcp', server: 'macro_internal', tool: 'ExecuteCode' },
  status,
  detail: { input: { source }, output },
});

test('every live app with a Macro slug is in the registry read', () => {
  const apps = registryApps();
  const live = apps.filter((app) => app.live);
  expect(live.length).toBeGreaterThan(40);
  expect(apps.find((app) => app.id === 'slack')?.slugs).toEqual([
    'slack',
    'slack_v2',
  ]);
  expect(apps.find((app) => app.id === 'linear')?.name).toBe('Linear');
});

test("the read tools are the live check's, arguments included", () => {
  const tools = readTools();
  expect(tools.get('linear')).toEqual({ tool: 'list_teams', args: {} });
  expect(tools.get('google_drive')).toEqual({
    tool: 'list_recent_files',
    args: { pageSize: 1 },
  });
  expect(tools.get('datadog_us5')?.tool).toBe('search_datadog_dashboards');
  // GOING_LIVE in live.rs: pending apps whose read is ready before they are.
  const live = readFileSync(
    join(import.meta.dir, '..', '..', 'crates', 'connect_integration', 'src', 'live.rs'),
    'utf8',
  );
  const going = [
    ...(live.match(/const GOING_LIVE[^=]*=\s*&\[([^\]]*)\]/)?.[1] ?? '').matchAll(
      /"([^"]+)"/g,
    ),
  ].map(([, id]) => id);
  const checked = registryApps()
    .filter((app) => app.live || going.includes(app.id))
    .map((a) => a.id);
  for (const app of tools.keys()) expect(checked).toContain(app);
});

test('the probe carries its nonce and returns no vendor content', () => {
  const source = probeSource(
    ['linear'],
    { tool: 'list_teams', args: {} },
    nonce,
  );
  expect(source).toContain(nonce);
  expect(source).toContain('"tool":"list_teams"');
  expect(source).not.toContain('result.content');
  expect(source).not.toContain('structuredContent');
});

test('the probe is typed, as Macro checks it strictly before it runs', () => {
  const source = probeSource(
    ['linear'],
    { tool: 'list_teams', args: {} },
    nonce,
  );
  expect(source).toContain('main({macro, execution}: CodeContext)');
  expect(source).toContain('const want: Want =');
  expect(source).toContain('const out: Out =');
  expect(source).toContain('(a: {key: string})');
  expect(source).toContain('(t: {name: string})');
  // Macro's ConnectedTool has no MCP annotations; reading one is a type error.
  expect(source).not.toContain('annotations');
});

test("Macro refusing the probe's types is its own failure", () => {
  const refused = {
    status: 'failed',
    error:
      "The program wasn't run: it doesn't type-check against the Macro SDK.",
  };
  expect(verdictIn(log(toolUse('completed', refused)), nonce)).toEqual({
    failed: "Macro refused the probe: it doesn't type-check",
  });
});

test('a completed run with our verdict is found', () => {
  const found = verdictIn(
    log(toolUse('completed', { result: { data: verdict() } })),
    nonce,
  );
  expect(found).toEqual({ verdict: verdict() });
});

test("another run's verdict is not ours", () => {
  const other = verdict({ nonce: 'e2eother' });
  expect(
    verdictIn(
      log(toolUse('completed', { result: { data: other } }, 'e2eother')),
      nonce,
    ),
  ).toBeNull();
});

test('a pending run is nothing yet, a failed one is a failure', () => {
  expect(verdictIn(log(toolUse('running', null)), nonce)).toBeNull();
  expect(
    verdictIn(log(toolUse('failed', { status: 'failed' })), nonce),
  ).toEqual({ failed: 'the agent ran the check and it failed' });
  expect(
    verdictIn(log(toolUse('completed', { result: { data: 'done' } })), nonce),
  ).toEqual({ failed: 'the check ran but returned no verdict' });
});

test('judging a verdict', () => {
  expect(judge('linear', verdict())).toEqual({
    app: 'linear',
    result: 'pass',
    reason: '70 tools, list_teams ok',
    read: 'list_teams',
  });
  expect(
    judge('notion', verdict({ read: 'tools/list', isError: null })),
  ).toEqual({
    app: 'notion',
    result: 'pass',
    reason: '70 tools, tools/list counts as the read',
    read: 'tools/list',
  });
  expect(judge('linear', verdict({ isError: true })).result).toBe('fail');
  expect(
    judge('linear', verdict({ error: 'not_connected', app: null })).reason,
  ).toBe("Macro's agent does not see the app as connected");
});

test('the text report ends in a summary', () => {
  expect(
    text([
      judge('linear', verdict()),
      { app: 'stripe', result: 'skip', reason: 'no connection', read: null },
    ]),
  ).toBe(
    'PASS linear: 70 tools, list_teams ok\nSKIP stripe: no connection\nSUMMARY pass=1 fail=0 skip=1',
  );
});
