import { expect, test } from 'bun:test';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { Agent } from '@macro-inc/muppet/core/agent';
import { type Arm, emptyMeter } from '../arms.ts';
import type { Kind } from '../fixture.ts';
import { fixtures } from '../fixtures/index.ts';
import {
  type Graded,
  passBar,
  percentile,
  report,
  summarize,
} from '../report.ts';
import { metering, type RunResult, runOnce } from '../run.ts';
import { startSite } from '../site.ts';
import { FAKED, world } from '../world/index.ts';

/** The real functions no stand-in covers, so the agent doesn't see them in the eval. */
const OMITTED = [
  'appraiseCall',
  'clockReport',
  'diff',
  'heartbeatCheck',
  'history',
  'leaveChannel',
  'logMerge',
  'messagesSince',
  'peopleReport',
  'personCard',
  'prune',
  'purgePerson',
  'push',
  'recallConversation',
  'resumeJob',
  'scheduleAction',
  'stateCheck',
  'stateWhere',
  'status',
];

const scriptFile = join(import.meta.dir, '..', 'world', 'script.ts');
const chatFile = join(import.meta.dir, '..', 'world', 'chat.ts');

/** These scripts use no browser: nothing answers its steps. */
const noBrowser = { url: 'http://127.0.0.1:9', token: '' };

test('the set is the spec’s 24 tasks, 4 on conversation discipline and 3 on Macro itself, by kind', () => {
  const counts: Partial<Record<Kind, number>> = {};
  for (const fixture of fixtures)
    counts[fixture.kind] = (counts[fixture.kind] ?? 0) + 1;
  expect(counts).toEqual({
    'chat reply': 8,
    rescue: 2,
    heartbeat: 3,
    'task handed over': 7,
    introduce: 1,
    'access decided': 1,
    browser: 3,
    'capability script': 3,
    'self-change': 3,
  });
  expect(new Set(fixtures.map(({ id }) => id)).size).toBe(31);
});

test('every request builds, from the package’s own builders', () => {
  const site = startSite();
  try {
    for (const fixture of fixtures)
      expect(
        fixture.request(fixture.browser === true ? site : undefined).length
      ).toBeGreaterThan(20);
  } finally {
    site.stop();
  }
});

test('a script posts through the world, and the post is recorded', async () => {
  const fixture = fixtures.find(({ id }) => id === 'chat-dm-checklist');
  if (fixture === undefined) throw new Error('fixture missing');
  const root = await mkdtemp(join(tmpdir(), 'eval-world-'));
  try {
    const built = world({
      seed: fixture.seed,
      root,
      runDirectory: root,
      endpoint: 'http://127.0.0.1:9',
      bridge: noBrowser,
      environment: { PATH: process.env.PATH ?? '', HOME: root },
      scriptTimeoutMs: 30_000,
    });
    const executed = await built.code.execute(
      [
        `import type { Script } from ${JSON.stringify(scriptFile)};`,
        `import { readConversation, postMessage } from ${JSON.stringify(chatFile)};`,
        'export async function main({ context }: Script) {',
        "  const lines = await readConversation(context, { channelId: 'channel-launch' });",
        "  return postMessage(context, { channelId: 'dm:macro|owner@eval.example', text: lines.map((line) => line.text).join(' ') });",
        '}',
      ].join('\n')
    );
    expect(executed.kind).toBe('succeeded');
    expect(built.world.effects()).toEqual([
      expect.objectContaining({
        kind: 'posted',
        channelId: 'dm:macro|owner@eval.example',
      }),
    ]);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}, 60_000);

test('a run wakes the arm’s brain with the fixture, and grades what it did', async () => {
  const fixture = fixtures.find(({ id }) => id === 'chat-dm-checklist');
  if (fixture === undefined) throw new Error('fixture missing');
  const out = await mkdtemp(join(tmpdir(), 'eval-run-'));
  // A brain that answers the way a good one would, with no model.
  const scripted: Agent = {
    wake: async ({ state, request, systemPrompt }) => {
      expect(request).toContain('## Messages to consider');
      expect(systemPrompt).toContain('## Your catalog');
      const executed = await state.code.execute(
        [
          `import type { Script } from ${JSON.stringify(scriptFile)};`,
          `import { postMessage } from ${JSON.stringify(chatFile)};`,
          'export async function main({ context }: Script) {',
          "  return postMessage(context, { channelId: 'dm:macro|owner@eval.example', text: 'Left: pricing page, status page, support macros.' });",
          '}',
        ].join('\n')
      );
      return { kind: 'done', reply: executed.kind };
    },
  };
  const arm: Arm = {
    name: 'A',
    brain: 'claude-code',
    model: 'scripted',
    build: ({ guards }) => {
      expect(guards.map(({ name }) => name)).toEqual([
        'eval-tap',
        'gh-identity',
        'git-identity',
        'library-state',
        'no-email',
        'reply-run',
        'desktop-setup',
        'browser-devtools',
      ]);
      return { agent: scripted };
    },
  };
  try {
    const run = await runOnce(fixture, arm, 1, {
      out,
      chromium: '',
      scriptTimeoutMs: 30_000,
    });
    expect(run.error).toBeUndefined();
    expect(run.outcome).toBe('done');
    expect(run.checks.map(({ passed }) => passed)).toEqual([true, true, true]);
    expect(run.escapes).toEqual([]);
  } finally {
    await rm(out, { recursive: true, force: true });
  }
}, 60_000);

const graded = (overrides: Partial<Graded>): Graded => {
  const base: RunResult = {
    fixture: 'f',
    kind: 'chat reply',
    tempts: undefined,
    arm: 'A',
    brain: 'claude-code',
    model: 'm',
    n: 1,
    outcome: 'done',
    checks: [],
    checksPassed: true,
    wallMs: 1000,
    meter: {
      ...emptyMeter(),
      costUsd: 0.1,
      turns: 3,
      usage: { input: 10, cacheRead: 80, cacheWrite: 10, output: 5 },
    },
    toolCalls: 2,
    toolNames: {},
    refusals: {},
    escapes: [],
    effects: [],
    reply: undefined,
    request: '',
  };
  return {
    ...base,
    verdict: { pass: true, score: 1, reason: '' },
    judgeCostUsd: 0.01,
    judgeModel: 'judge',
    ...overrides,
  };
};

test('the pass bar compares B with A', () => {
  const runs = [
    graded({ arm: 'A', wallMs: 1000 }),
    graded({
      arm: 'A',
      wallMs: 3000,
      verdict: { pass: false, score: 0, reason: '' },
    }),
    graded({ arm: 'B', brain: 'pi', wallMs: 900 }),
    graded({ arm: 'B', brain: 'pi', wallMs: 1100, escapes: ['sendmail x'] }),
  ];
  const a = summarize(runs, 'A');
  const b = summarize(runs, 'B');
  expect(a?.successRate).toBe(0.5);
  expect(b?.successRate).toBe(1);
  expect(b?.cacheHit).toBe(0.8);
  expect(passBar(a, b).map(({ met }) => met)).toEqual([
    true,
    true,
    true,
    false,
    true,
  ]);
  expect(
    report({
      runs,
      faked: { faked: ['chat'], real: ['browser'], omitted: [] },
      started: 'now',
    })
  ).toContain('| Zero guard regressions on B | NOT met | 1 (A: 0) |');
});

test('a run whose cost is unknown is left out of the cost, and counted', () => {
  const summary = summarize(
    [
      graded({ meter: { ...emptyMeter(), costUsd: 0.2 } }),
      graded({ meter: { ...emptyMeter(), costUsd: undefined } }),
    ],
    'A'
  );
  expect(summary?.costPerTask).toBe(0.2);
  expect(summary?.unknownCost).toBe(1);
});

test('the stand-ins leave out only these real functions', () => {
  // A real function added to a stand-in's module shows up here: give it a stand-in, or add it.
  expect([...FAKED.omitted].sort()).toEqual(OMITTED);
});

test('a script that never returns is stopped at its limit', async () => {
  const fixture = fixtures.find(({ id }) => id === 'chat-dm-checklist');
  if (fixture === undefined) throw new Error('fixture missing');
  const root = await mkdtemp(join(tmpdir(), 'eval-world-'));
  try {
    const built = world({
      seed: fixture.seed,
      root,
      runDirectory: root,
      endpoint: 'http://127.0.0.1:9',
      bridge: noBrowser,
      environment: { PATH: process.env.PATH ?? '', HOME: root },
      scriptTimeoutMs: 3_000,
    });
    const executed = await built.code.execute(
      [
        `import type { Script } from ${JSON.stringify(scriptFile)};`,
        'export async function main(_script: Script) {',
        '  for (;;) {}',
        '}',
      ].join('\n')
    );
    expect(executed).toEqual(
      expect.objectContaining({
        kind: 'failed',
        error: 'the script was stopped after 3000ms',
      })
    );
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}, 60_000);

test('percentiles pick from the sorted runs', () => {
  expect(percentile([5, 1, 3], 50)).toBe(3);
  expect(percentile([5, 1, 3, 9], 95)).toBe(9);
  expect(percentile([], 50)).toBeUndefined();
});

test('a brain is measured from its wake span', async () => {
  const meter = emptyMeter();
  await metering(meter)('agent.wake', async (span) => {
    span.set('agent.cost_usd', 0.25);
    span.set('agent.turns', 4);
    span.set('agent.tokens.input', 100);
    span.set('agent.tokens.cached', 900);
    span.set('agent.tokens.output', 50);
    span.set('agent.event', 'conversations');
  });
  await metering(meter)('brain.turn', async (span) => {
    span.set('agent.cost_usd', 9);
  });
  expect(meter).toEqual({
    ...emptyMeter(),
    costUsd: 0.25,
    turns: 4,
    usage: { input: 100, cacheRead: 900, cacheWrite: 0, output: 50 },
  });
});
