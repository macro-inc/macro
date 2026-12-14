import 'temporal-polyfill/global';
import { expect, test } from 'bun:test';
import {
  captureCookieJar,
  flowHealth,
  flowLogs,
  listFlows,
  optimizeFlow,
  recordFlow,
  repairFlow,
  rollbackFlow,
  runFlow,
  saveFlow,
} from '../index.ts';
import { browserDefinition, definition, rig } from './rig.ts';

const invoices = async () => ({ open: 3 });

test('a flow that breaks is repaired as v2, and the log and health show it helped', async () => {
  const { needs, script, context } = rig();
  let vendorChanged = false;
  await saveFlow(needs, {
    name: 'open-invoices',
    definition: definition(),
    script: script('v1', async ({ api }) => {
      if (vendorChanged) throw new Error('the invoices list moved to /v2');
      return (
        await api.request({
          credential: 'billing',
          url: 'https://api.billing.example/v1/invoices',
        })
      ).body;
    }),
  });
  expect((await runFlow(needs, { name: 'open-invoices' })).outcome).toBe('ok');

  vendorChanged = true;
  context.clock.advance(60_000);
  const broke = await runFlow(needs, { name: 'open-invoices' });
  expect(broke.outcome).toBe('failed');
  expect(broke.errorMessage).toBe('the invoices list moved to /v2');
  expect(broke.repair).toEqual({ failingRunId: broke.runId, from: 1 });

  // The errand is done by hand, then the flow rebuilt from it.
  context.clock.advance(60_000);
  const repaired = await repairFlow(needs, {
    name: 'open-invoices',
    failingRunId: broke.runId,
    script: script('v2', invoices),
  });
  expect(repaired).toMatchObject({ outcome: 'repaired', from: 1, to: 2 });
  context.clock.advance(60_000);
  const after = await runFlow(needs, { name: 'open-invoices' });
  expect(after).toMatchObject({
    outcome: 'ok',
    version: 2,
    output: { open: 3 },
  });

  const lines = (await flowLogs(needs, { name: 'open-invoices' })).map(
    (entry) =>
      entry.kind === 'run'
        ? `${entry.outcome}(v${entry.version})`
        : entry.kind === 'repair'
          ? `repair(v${entry.from}->v${entry.to})`
          : entry.kind
  );
  const order = ['failed(v1)', 'repair(v1->v2)', 'ok(v2)'].map((line) =>
    lines.lastIndexOf(line)
  );
  expect(order.every((at) => at >= 0)).toBe(true);
  expect([...order].sort((a, b) => a - b)).toEqual(order);
  const repairLine = (await flowLogs(needs, { kinds: ['repair'] }))[0];
  expect(repairLine).toMatchObject({
    from: 1,
    to: 2,
    failingRunId: broke.runId,
    outcome: 'repaired',
  });

  const [health] = await flowHealth(needs, { name: 'open-invoices' });
  expect(health).toMatchObject({
    flow: 'open-invoices',
    status: 'healthy',
    current: 2,
  });
  expect(health?.versions.find((v) => v.version === 1)).toMatchObject({
    ok: 1,
    failed: 1,
    successRate: 0.5,
  });
  expect(health?.versions.find((v) => v.version === 2)?.successRate).toBe(1);
  expect(health?.repairs).toEqual([
    expect.objectContaining({
      from: 1,
      to: 2,
      before: 0.5,
      after: 1,
      improved: true,
    }),
  ]);
  expect(health?.lastFailures[0]).toMatchObject({
    runId: broke.runId,
    version: 1,
  });
});

test('every run line carries what a reader needs', async () => {
  const { needs, script, context } = rig();
  await saveFlow(needs, {
    name: 'open-invoices',
    definition: definition(),
    script: script('v1', invoices),
  });
  await runFlow(needs, { name: 'open-invoices' });
  const [line] = await flowLogs(needs, { kinds: ['run'] });
  expect(line).toMatchObject({
    kind: 'run',
    flow: 'open-invoices',
    version: 1,
    runId: 'run-1',
    startedAt: '2026-12-10T10:00:00Z',
    endedAt: '2026-12-10T10:00:00Z',
    outcome: 'ok',
    dryRun: false,
    retries: 0,
    reauth: false,
    durationMs: 0,
    cost: 0,
  });
  expect(context.log.file('flows')).toContain('/state/log');
});

test('a dry run stops before the first write and says what it would have done', async () => {
  const { needs, script, sent } = rig();
  let wrote = false;
  await saveFlow(needs, {
    name: 'pay-invoice',
    definition: definition({
      goal: 'Pay an invoice',
      writes: true,
      inputs: { id: { description: 'The invoice', required: true } },
    }),
    script: script('pay', async ({ api, input, write }) => {
      await api.request({
        credential: 'billing',
        url: 'https://api.billing.example/v1/invoices',
      });
      await api.request({
        credential: 'billing',
        url: `https://api.billing.example/v1/invoices/${String(input.id)}/pay?token=abc`,
        method: 'POST',
      });
      await write('mark it paid', async () => {
        wrote = true;
      });
      return 'paid';
    }),
  });
  const dry = await runFlow(needs, {
    name: 'pay-invoice',
    input: { id: 'in_1' },
    dryRun: true,
  });
  expect(dry).toMatchObject({
    outcome: 'dry-run',
    wouldDo: 'POST https://api.billing.example/v1/invoices/in_1/pay',
  });
  expect(sent.map(({ method }) => method)).toEqual(['GET']);
  expect(wrote).toBe(false);

  const real = await runFlow(needs, {
    name: 'pay-invoice',
    input: { id: 'in_1' },
  });
  expect(real.outcome).toBe('ok');
  expect(wrote).toBe(true);
  await expect(runFlow(needs, { name: 'pay-invoice' })).rejects.toThrow(
    'input: id is required'
  );
});

test('write() alone stops a dry run of a browser flow', async () => {
  const { needs, script, state } = rig();
  state.jar = true;
  await saveFlow(needs, {
    name: 'ads-pause',
    definition: browserDefinition({ writes: true }),
    script: script('pause', async ({ write }) =>
      write('click Pause', async () => 'paused')
    ),
  });
  expect(
    await runFlow(needs, { name: 'ads-pause', dryRun: true })
  ).toMatchObject({
    outcome: 'dry-run',
    wouldDo: 'click Pause',
  });
});

test('rollback makes an earlier version run, and keeps every version', async () => {
  const { needs, script } = rig();
  await saveFlow(needs, {
    name: 'open-invoices',
    definition: definition(),
    script: script('v1', async () => 'one'),
  });
  await saveFlow(needs, {
    name: 'open-invoices',
    definition: definition(),
    script: script('v2', async () => 'two'),
  });
  expect((await runFlow(needs, { name: 'open-invoices' })).output).toBe('two');
  expect(
    await rollbackFlow(needs, { name: 'open-invoices', version: 1 })
  ).toEqual({ from: 2, to: 1 });
  expect((await runFlow(needs, { name: 'open-invoices' })).output).toBe('one');
  expect(
    (await runFlow(needs, { name: 'open-invoices', version: 2 })).output
  ).toBe('two');
  const [listed] = await listFlows(needs);
  expect(listed).toMatchObject({
    name: 'open-invoices',
    current: 1,
    versions: 2,
  });
  expect(await flowLogs(needs, { kinds: ['version'] })).toEqual([
    expect.objectContaining({ action: 'saved', to: 1 }),
    expect.objectContaining({ action: 'saved', from: 1, to: 2 }),
    expect.objectContaining({ action: 'rollback', from: 2, to: 1 }),
  ]);
  await expect(
    rollbackFlow(needs, { name: 'open-invoices', version: 7 })
  ).rejects.toThrow('not 7');
  // A third save never reuses a number.
  expect(
    (
      await saveFlow(needs, {
        name: 'open-invoices',
        definition: definition(),
        script: script('v3', async () => 'three'),
      })
    ).version
  ).toBe(3);
});

test('a vault item that can’t be used refuses the run before it starts, and is logged', async () => {
  const { needs, script, state, sent } = rig();
  await saveFlow(needs, {
    name: 'open-invoices',
    definition: definition(),
    script: script('v1', invoices),
  });
  state.unusable = ['billing'];
  const refused = await runFlow(needs, { name: 'open-invoices' });
  expect(refused).toMatchObject({
    outcome: 'missing-credential',
    missing: ['billing'],
  });
  expect(refused.repair).toBeUndefined();
  expect(sent).toEqual([]);
  expect(await flowLogs(needs, { kinds: ['run'] })).toEqual([
    expect.objectContaining({
      outcome: 'missing-credential',
      missing: ['billing'],
    }),
  ]);
  const [health] = await flowHealth(needs);
  expect(health).toMatchObject({ status: 'blocked' });
});

test('secrets never reach the log', async () => {
  const { needs, script, logText } = rig();
  // A Slack-shaped token, built here so no token sits in the source.
  const token = [
    'xoxb',
    '1234567890',
    '1234567890123',
    'AbCdEfGhIjKlMnOpQrStUvWx',
  ].join('-');
  await saveFlow(needs, {
    name: 'leaky',
    definition: definition(),
    script: script('leaky', async () => {
      throw new Error(`the vendor said: bad token ${token}`);
    }),
  });
  await saveFlow(needs, {
    name: 'output',
    definition: definition(),
    script: script('output', async () => ({ token })),
  });
  const failed = await runFlow(needs, { name: 'leaky' });
  expect(failed.errorMessage).not.toContain(token);
  const ran = await runFlow(needs, { name: 'output' });
  expect(JSON.stringify(ran.output)).not.toContain(token);
  await recordFlow(needs, {
    name: 'leaky',
    goal: 'Check the token',
    steps: [
      {
        action: 'open',
        url: `https://api.billing.example/keys?key=${token}`,
        detail: `pasted ${token}`,
      },
    ],
  });
  const text = await logText();
  expect(text).toContain('leaky');
  expect(text).not.toContain(token);
});

test('a browser flow without a jar takes one from your browser and runs', async () => {
  const { needs, script, state, captures } = rig();
  state.capture = {
    kind: 'captured',
    cookies: 4,
    expiresAt: '2027-01-01T00:00:00Z',
  };
  await saveFlow(needs, {
    name: 'ads-status',
    definition: browserDefinition(),
    script: script('status', async ({ page }) => page?.url),
  });
  expect(await runFlow(needs, { name: 'ads-status' })).toMatchObject({
    outcome: 'ok',
    output: 'https://ads.example/status',
  });
  expect(captures).toEqual(['ads-status']);
  expect((await flowLogs(needs, { kinds: ['run'] }))[0]).toMatchObject({
    reauth: true,
    retries: 0,
  });
});

test('a lost session signs in again once and retries', async () => {
  const { needs, script, state, captures } = rig();
  state.jar = true;
  state.capture = { kind: 'captured', cookies: 2 };
  let attempts = 0;
  await saveFlow(needs, {
    name: 'ads-status',
    definition: browserDefinition(),
    script: script('status', async ({ page }) => {
      attempts++;
      if (attempts === 1 && page !== undefined) {
        page.url = 'https://ads.example/login?next=status';
        throw new Error('no status element');
      }
      return 'approved';
    }),
  });
  expect(await runFlow(needs, { name: 'ads-status' })).toMatchObject({
    outcome: 'ok',
    output: 'approved',
  });
  expect(captures).toHaveLength(1);
  expect((await flowLogs(needs, { kinds: ['run'] }))[0]).toMatchObject({
    reauth: true,
    retries: 1,
  });
});

test('a sign-in only a person can do parks the flow once, messaging nobody', async () => {
  const { needs, script, state, parked } = rig();
  state.jar = false;
  state.capture = { kind: 'empty' };
  await saveFlow(needs, {
    name: 'ads-status',
    definition: browserDefinition(),
    script: script('status', async () => 'x'),
  });
  const first = await runFlow(needs, { name: 'ads-status' });
  expect(first).toMatchObject({
    outcome: 'needs-human',
    parked: { reason: 'human-sign-in', taskId: 'task-1' },
  });
  expect(first.repair).toBeUndefined();
  await runFlow(needs, { name: 'ads-status' });
  expect(parked).toEqual([
    {
      flow: 'ads-status',
      goal: 'Read the ads review status',
      version: 1,
      reason: 'human-sign-in',
    },
  ]);
  expect(await flowLogs(needs, { kinds: ['parked'] })).toHaveLength(1);
  expect((await listFlows(needs))[0]?.parked?.reason).toBe('human-sign-in');

  // Once a person signed in, a run that works unparks it.
  state.jar = true;
  expect((await runFlow(needs, { name: 'ads-status' })).parked).toBeUndefined();
  expect((await listFlows(needs))[0]?.parked).toBeUndefined();
});

test('an api flow whose key stops working is a person’s step, not a repair', async () => {
  const { needs, script, state } = rig();
  state.answer = () => ({ status: 401, headers: {}, body: {} });
  await saveFlow(needs, {
    name: 'open-invoices',
    definition: definition(),
    script: script('v1', async ({ api }) =>
      api.request({
        credential: 'billing',
        url: 'https://api.billing.example/v1/invoices?key=1',
      })
    ),
  });
  expect(await runFlow(needs, { name: 'open-invoices' })).toMatchObject({
    outcome: 'needs-human',
    parked: { reason: 'human-sign-in' },
  });
});

test('two failed repairs in a row park the flow, and the old version keeps running', async () => {
  const { needs, script, parked } = rig();
  const broken = async () => {
    throw new Error('still broken');
  };
  await saveFlow(needs, {
    name: 'open-invoices',
    definition: definition(),
    script: script('v1', broken),
  });
  const failing = await runFlow(needs, { name: 'open-invoices' });
  const first = await repairFlow(needs, {
    name: 'open-invoices',
    failingRunId: failing.runId,
    script: script('try-1', broken),
  });
  expect(first).toMatchObject({ outcome: 'failed', from: 1, to: 2 });
  expect(first.parked).toBeUndefined();
  const second = await repairFlow(needs, {
    name: 'open-invoices',
    failingRunId: failing.runId,
    script: script('try-2', broken),
  });
  expect(second).toMatchObject({
    outcome: 'failed',
    to: 3,
    parked: { reason: 'repairs-failed' },
  });
  expect(parked).toEqual([
    expect.objectContaining({
      flow: 'open-invoices',
      reason: 'repairs-failed',
    }),
  ]);
  expect((await listFlows(needs))[0]?.current).toBe(1);
  const [health] = await flowHealth(needs);
  expect(health?.repairs.map(({ improved }) => improved)).toEqual([
    false,
    false,
  ]);
});

test('a repair needs a failed run of that flow', async () => {
  const { needs, script } = rig();
  await saveFlow(needs, {
    name: 'open-invoices',
    definition: definition(),
    script: script('v1', invoices),
  });
  const ok = await runFlow(needs, { name: 'open-invoices' });
  await expect(
    repairFlow(needs, {
      name: 'open-invoices',
      failingRunId: ok.runId,
      script: script('v2', invoices),
    })
  ).rejects.toThrow('no failed run');
});

test('saveFlow refuses a script that doesn’t type-check, a bad definition, and a bad name', async () => {
  const { needs, script, store } = rig();
  await expect(
    saveFlow(needs, {
      name: 'open-invoices',
      definition: definition(),
      script: 'TYPE ERROR',
    })
  ).rejects.toThrow('type-check');
  await expect(
    saveFlow(needs, {
      name: 'open-invoices',
      definition: definition({ goal: 'two\nlines' }),
      script: script('v1', invoices),
    })
  ).rejects.toThrow('goal');
  await expect(
    saveFlow(needs, {
      name: 'Open Invoices',
      definition: definition(),
      script: script('v1', invoices),
    })
  ).rejects.toThrow('name');
  await expect(
    saveFlow(needs, {
      name: 'ads',
      definition: browserDefinition({ loginUrl: undefined }),
      script: script('v1', invoices),
    })
  ).rejects.toThrow('loginUrl');
  expect(await store.names()).toEqual([]);
});

test('a script changed by hand since it was saved is refused, never run unchecked', async () => {
  const { needs, script, context, store } = rig();
  await saveFlow(needs, {
    name: 'open-invoices',
    definition: definition(),
    script: script('v1', invoices),
  });
  const file = store.paths('open-invoices').script(1);
  await context.disk.write(file, script('edited', invoices));
  expect(await runFlow(needs, { name: 'open-invoices' })).toMatchObject({
    outcome: 'failed',
    errorMessage: expect.stringContaining('changed since it was saved'),
  });
});

test('a corrupt flow.json is said, not taken for no flow', async () => {
  const { needs, store, context } = rig();
  await context.disk.write(store.paths('open-invoices').index, '{ nope');
  await expect(runFlow(needs, { name: 'open-invoices' })).rejects.toThrow(
    "can't be read"
  );
  await expect(runFlow(needs, { name: 'missing' })).rejects.toThrow(
    'no flow named missing'
  );
});

test('an optimize pass is a later task of its own, logged when it starts and when it saves', async () => {
  const { needs, script, later, context } = rig();
  const { record } = await recordFlow(needs, {
    name: 'open-invoices',
    goal: 'List the open invoices',
    guidance: 'Billing, then Invoices, filter Open',
    steps: [
      { action: 'open', url: 'https://billing.example/invoices?status=open' },
      { action: 'read', detail: 'three open' },
    ],
  });
  expect(record).toContain('state/private/flows/open-invoices/record-');
  expect(context.disk.files.get(record)).toContain(
    'https://billing.example/invoices"'
  );

  const { optimizeId, taskId } = await optimizeFlow(needs, {
    name: 'open-invoices',
    goal: 'List the open invoices',
  });
  expect(taskId).toBe('task-later-1');
  expect(later[0]?.task).toContain(optimizeId);
  expect(later[0]?.task).toContain('message nobody');
  context.clock.advance(120_000);
  await saveFlow(needs, {
    name: 'open-invoices',
    definition: definition(),
    script: script('v1', invoices),
    optimizeId,
  });
  expect(await flowLogs(needs, { kinds: ['optimize'] })).toEqual([
    expect.objectContaining({ phase: 'started', optimizeId, taskId }),
    expect.objectContaining({
      phase: 'finished',
      optimizeId,
      version: 1,
      durationMs: 120_000,
    }),
  ]);
});

test('captureCookieJar is for a flow that exists', async () => {
  const { needs, script, state } = rig();
  await expect(captureCookieJar(needs, { name: 'ads-status' })).rejects.toThrow(
    'no flow named'
  );
  state.capture = { kind: 'captured', cookies: 1 };
  await saveFlow(needs, {
    name: 'ads-status',
    definition: browserDefinition(),
    script: script('s', async () => 1),
  });
  expect(await captureCookieJar(needs, { name: 'ads-status' })).toEqual({
    kind: 'captured',
    cookies: 1,
  });
});

test('health looks only at its window', async () => {
  const { needs, script, context } = rig();
  await saveFlow(needs, {
    name: 'open-invoices',
    definition: definition(),
    script: script('v1', invoices),
  });
  await runFlow(needs, { name: 'open-invoices' });
  context.clock.advance(10 * 24 * 60 * 60 * 1000);
  expect((await flowHealth(needs))[0]).toMatchObject({
    status: 'unused',
    versions: [],
  });
  expect((await flowHealth(needs, { days: 30 }))[0]?.versions).toHaveLength(1);
  await expect(flowHealth(needs, { days: 0 })).rejects.toThrow('days');
});
