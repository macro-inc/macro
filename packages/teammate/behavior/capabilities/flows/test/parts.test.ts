import 'temporal-polyfill/global';
import { expect, test } from 'bun:test';
import { join } from 'node:path';
import { checker } from '@macro-inc/muppet/utilities/scripts';
import typescript from 'typescript';
import { passthrough } from '../../../agent/trace.ts';
import { flowsClient, flowsHandler } from '../bridge.ts';
import { atLoginUrl, type JarCookie, jarFresh, jarOf } from '../jar.ts';
import { scriptTypes } from '../script.ts';
import { flowsSection } from '../section.ts';
import { definition } from './rig.ts';

const cookie = (over: Partial<JarCookie>): JarCookie => ({
  name: 'session',
  value: 'secret-value',
  domain: '.ads.example',
  path: '/',
  expires: -1,
  httpOnly: true,
  secure: true,
  sameSite: 'Lax',
  ...over,
});

test('a jar keeps only the flow’s hosts’ cookies, and runs out with its first expiring one', () => {
  const jar = jarOf(
    [
      cookie({ domain: '.ads.example', expires: 1_798_761_600 }),
      cookie({ domain: 'business.ads.example', expires: 1_798_675_200 }),
      cookie({ domain: '.tracker.example' }),
      cookie({ domain: 'ads.example' }),
    ],
    ['business.ads.example']
  );
  expect(jar.cookies.map(({ domain }) => domain)).toEqual([
    '.ads.example',
    'business.ads.example',
    'ads.example',
  ]);
  expect(jar.expiresAt).toBe('2026-12-31T00:00:00Z');
  expect(jarFresh(jar, Temporal.Instant.from('2026-12-30T00:00:00Z'))).toBe(
    true
  );
  expect(jarFresh(jar, Temporal.Instant.from('2026-12-31T00:00:01Z'))).toBe(
    false
  );
  expect(
    jarFresh({ cookies: [] }, Temporal.Instant.from('2026-12-30T00:00:00Z'))
  ).toBe(false);
  expect(jarOf([cookie({})], ['ads.example']).expiresAt).toBeUndefined();
});

test('the login page is its origin and path, whatever the query', () => {
  expect(
    atLoginUrl('https://ads.example/login?next=x', 'https://ads.example/login')
  ).toBe(true);
  expect(
    atLoginUrl('https://ads.example/status', 'https://ads.example/login')
  ).toBe(false);
  expect(atLoginUrl('not a url', 'https://ads.example/login')).toBe(false);
});

test('a script’s process runs a flow through the agent’s, and hears its refusals', async () => {
  const handler = flowsHandler({
    run: async (input) => {
      if (input.name === 'missing') throw new Error('no flow named missing');
      return {
        runId: 'run-1',
        flow: input.name,
        version: 2,
        outcome: 'dry-run',
        wouldDo: 'click Pay',
      };
    },
    captureJar: async () => ({ kind: 'empty' }),
  });
  const client = flowsClient({
    relay: async () => ({ url: 'http://relay', token: 'capability' }),
    keyHeader: 'x-relay-key',
    send: handler,
    trace: passthrough,
  });
  expect(await client.run({ name: 'ads-pause', dryRun: true })).toEqual({
    runId: 'run-1',
    flow: 'ads-pause',
    version: 2,
    outcome: 'dry-run',
    wouldDo: 'click Pay',
  });
  expect(await client.captureJar('ads-status')).toEqual({ kind: 'empty' });
  await expect(client.run({ name: 'missing' })).rejects.toThrow(
    'no flow named missing'
  );
  expect(
    (
      await handler(
        new Request('http://relay/local/flows/nope', { method: 'POST' })
      )
    ).status
  ).toBe(404);
});

test('the wake lists the flows, and says which are parked', () => {
  const version = {
    version: 1,
    createdAt: '2026-12-10T10:00:00Z',
    definition: definition(),
    scriptHash: 'h',
    cause: { kind: 'saved' as const },
  };
  expect(flowsSection([])).toBeUndefined();
  expect(
    flowsSection([
      { name: 'open-invoices', current: 1, versions: [version] },
      {
        name: 'ads-status',
        current: 1,
        versions: [version],
        parked: { at: '2026-12-10T10:00:00Z', reason: 'human-sign-in' },
      },
    ])
  ).toMatchSnapshot();
});

test('a flow script is held to its kind’s module type', () => {
  const root = join(import.meta.dir, '..', '..', '..', '..');
  const check = checker({ typescript, config: join(root, 'tsconfig.json') });
  const directory = join(root, '.scripts-test');
  const holder = (file: string, type: string) => ({
    [`${file}.check.ts`]: `import type { ${type} } from ${JSON.stringify(scriptTypes)};\nimport * as flow from ${JSON.stringify(file)};\nexport const checked: ${type} = flow;\n`,
  });
  const api = join(directory, 'api-flow.ts');
  expect(
    check.check({
      [api]: `import type { ApiFlowArgs } from '@macro-inc/teammate/capabilities/flows';
export const main = async ({ api }: ApiFlowArgs) =>
  (await api.request({ credential: 'billing', url: 'https://api.billing.example/v1/invoices' })).body;
`,
      ...holder(api, 'ApiFlowModule'),
    })
  ).toBeUndefined();
  const browser = join(directory, 'browser-flow.ts');
  const browserSource = `import type { BrowserFlowArgs } from '@macro-inc/teammate/capabilities/flows';
export const main = async ({ page, write }: BrowserFlowArgs) => {
  await page.goto('https://ads.example/status');
  return write('click Pause', () => page.click('text=Pause'));
};
`;
  expect(
    check.check({
      [browser]: browserSource,
      ...holder(browser, 'BrowserFlowModule'),
    })
  ).toBeUndefined();
  // A browser script isn't an api flow: its page may be missing there.
  expect(
    check.check({
      [browser]: browserSource,
      ...holder(browser, 'ApiFlowModule'),
    })
  ).toBeDefined();
  const none = join(directory, 'no-main.ts');
  expect(
    check.check({
      [none]: 'export const run = 1;\n',
      ...holder(none, 'ApiFlowModule'),
    })
  ).toBeDefined();
});
