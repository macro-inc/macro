import { expect, test } from 'bun:test';
import type { Agent, WakeContext, Woke } from '@macro-inc/muppet/core/agent';
import { fixedClock, join, memoryDisk } from '../../context/test/fakes.ts';
import {
  budgeted,
  type Caps,
  capped,
  capsOf,
  defaultCaps,
  fileCreditsTold,
  fileLedger,
  outOfCreditsLine,
  recordSpend,
} from '../budget.ts';
import { passthrough } from '../trace.ts';

const timeZone = 'America/New_York';
const directory = '/agent/state/run/budget';
const caps: Caps = { perRunUsd: 5, perDayUsd: 10 };

/** Credits, and an owner who hears every line, into `told`. */
const listening = (disk: ReturnType<typeof memoryDisk>, told: string[]) => ({
  credits: fileCreditsTold({ disk, join, directory }),
  owner: {
    tell: async (text: string) => {
      told.push(text);
      return { outcome: 'sent' as const };
    },
    log: async () => undefined,
    trace: passthrough,
  },
});

const wakeContext = (name = 'conversations'): WakeContext => ({
  request: 'hi',
  systemPrompt: '',
  event: { name, payload: {} },
  state: {
    code: {
      catalog: '',
      script: { file: '', name: '' },
      execute: async () => ({ kind: 'failed', error: 'no', logs: '' }),
      describe: async () => '',
    },
  },
});

/** An agent that counts its wakes and reports what it spent, as Claude's `record` does. */
const setup = (start = '2026-11-09T15:00:00Z') => {
  const disk = memoryDisk();
  const clock = fixedClock(start);
  const ledger = fileLedger({ disk, join, directory });
  const record = recordSpend({ ledger, clock, timeZone });
  const woken: string[] = [];
  const told: string[] = [];
  const inner: Agent = {
    wake: async ({ event }): Promise<Woke> => {
      woken.push(event.name);
      return { kind: 'done', reply: 'ok' };
    },
  };
  const agent = budgeted({
    agent: inner,
    ledger,
    caps,
    clock,
    timeZone,
    ...listening(disk, told),
  });
  return { disk, clock, ledger, record, woken, told, agent };
};

test('caps come from agent.json, or the documented defaults', () => {
  expect(defaultCaps).toEqual({ perRunUsd: 5, perDayUsd: 50 });
  expect(capsOf({})).toEqual(defaultCaps);
  expect(capsOf({ budgetUsdPerRun: 2, budgetUsdPerDay: 20 })).toEqual({
    perRunUsd: 2,
    perDayUsd: 20,
  });
});

test("a run's budget is the lower of its profile's and the per-run cap", () => {
  const profile = capped(
    (event: { readonly name: string }) => ({
      budgetUsd: event.name === 'schedules' ? 10 : 3,
      timeoutMs: 1,
    }),
    5
  );
  expect(profile({ name: 'schedules' })).toEqual({
    budgetUsd: 5,
    timeoutMs: 1,
  });
  expect(profile({ name: 'conversations' })).toEqual({
    budgetUsd: 3,
    timeoutMs: 1,
  });
});

test('every finished run is a line in the ledger for the owner’s day; a record with no cost is none', async () => {
  const { disk, record, ledger } = setup('2026-11-10T03:00:00Z');
  await record({ event: 'conversations', phase: 'start', session_id: 's' });
  await record({
    event: 'conversations',
    session_id: 's',
    result: 'success',
    cost_usd: 1.25,
  });
  await record({ event: 'schedules', result: 'timeout', ms: 5 });
  // 03:00 UTC is still the 9th in New York.
  const day = Temporal.PlainDate.from('2026-11-09');
  expect(await ledger.spent(day)).toBe(1.25);
  expect(disk.files.get(`${directory}/2026-11-09.jsonl`)).toBe(
    '{"at":"2026-11-10T03:00:00Z","event":"conversations","costUsd":1.25,"sessionId":"s"}\n'
  );
});

test('under the daily cap a wake goes through; at it, the wake is refused and the owner told once a day', async () => {
  const { record, woken, told, agent, clock } = setup();
  expect(await agent.wake(wakeContext())).toEqual({
    kind: 'done',
    reply: 'ok',
  });
  await record({ event: 'conversations', result: 'success', cost_usd: 6 });
  expect(await agent.wake(wakeContext())).toEqual({
    kind: 'done',
    reply: 'ok',
  });
  await record({ event: 'conversations', result: 'success', cost_usd: 4 });

  const first = await agent.wake(wakeContext('schedules'));
  const second = await agent.wake(wakeContext());
  expect(woken).toEqual(['conversations', 'conversations']);
  expect(first).toMatchObject({ kind: 'failed', reason: 'budget' });
  expect(second).toMatchObject({ kind: 'failed', reason: 'budget' });
  expect(told).toHaveLength(1);
  expect(told[0]).toContain('$10.00');
  expect(told[0]).toContain('budgetUsdPerDay');

  // The owner's next day starts with nothing spent.
  clock.advance(14 * 60 * 60_000);
  expect(await agent.wake(wakeContext())).toEqual({
    kind: 'done',
    reply: 'ok',
  });
});

test('the ledger and the notice survive a restart: a new process neither forgets the spend nor tells again', async () => {
  const { disk, record, clock } = setup();
  await record({ event: 'conversations', result: 'success', cost_usd: 11 });
  const ledger = fileLedger({ disk, join, directory });
  const told: string[] = [];
  const first = budgeted({
    agent: { wake: async () => ({ kind: 'done', reply: '' }) },
    ledger,
    caps,
    clock,
    timeZone,
    ...listening(disk, told),
  });
  expect(await first.wake(wakeContext())).toMatchObject({
    kind: 'failed',
    reason: 'budget',
  });
  const again = budgeted({
    agent: { wake: async () => ({ kind: 'done', reply: '' }) },
    ledger: fileLedger({ disk, join, directory }),
    caps,
    clock,
    timeZone,
    ...listening(disk, told),
  });
  expect(await again.wake(wakeContext())).toMatchObject({
    kind: 'failed',
    reason: 'budget',
  });
  expect(told).toHaveLength(1);
});

test('two wakes refused at once tell the owner once', async () => {
  const { record, agent, told } = setup();
  await record({ event: 'conversations', result: 'success', cost_usd: 10 });
  await Promise.all([agent.wake(wakeContext()), agent.wake(wakeContext())]);
  expect(told).toHaveLength(1);
});

test('a ledger line that does not parse is skipped, not counted', async () => {
  const { disk, ledger } = setup();
  disk.files.set(
    `${directory}/2026-11-09.jsonl`,
    'garbage\n{"at":"2026-11-09T15:00:00Z","event":"x","costUsd":2}\n'
  );
  expect(await ledger.spent(Temporal.PlainDate.from('2026-11-09'))).toBe(2);
});

/**
 * What a Pi wake ends with when the brain gateway refused a model call for
 * credits: the provider's message, with the gateway's code first, after Pi's
 * own prefix.
 */
const outOfCreditsWake =
  'provider_error: 403 {"type":"error","error":{"type":"permission_error","message":"out_of_ai_credits: You\'ve used this period\'s included AI. Add credits or turn on automatic reload to keep going."}}';

const credited = () => {
  const setup0 = setup();
  const told: string[] = [];
  const logged: object[] = [];
  const spans: Record<string, unknown>[] = [];
  let sending: 'sent' | 'failed' | 'timed_out' = 'sent';
  let ending: Woke = { kind: 'done', reply: 'ok' };
  const agent = budgeted({
    agent: {
      wake: async ({ event }): Promise<Woke> => {
        setup0.woken.push(event.name);
        return ending;
      },
    },
    ledger: setup0.ledger,
    caps,
    clock: setup0.clock,
    timeZone,
    credits: fileCreditsTold({ disk: setup0.disk, join, directory }),
    owner: {
      tell: async (text) => {
        if (sending === 'failed')
          return { outcome: 'failed', error: 'TypeError' };
        // A line that timed out may still arrive.
        told.push(text);
        return { outcome: sending };
      },
      log: async (entry) => {
        logged.push(entry);
      },
      trace: (_name, run) => {
        const span: Record<string, unknown> = {};
        spans.push(span);
        return run({
          set: (key, value) => {
            span[key] = value;
          },
          traceparent: () => undefined,
        });
      },
    },
  });
  return {
    ...setup0,
    agent,
    told,
    logged,
    spans,
    end: (next: Woke) => {
      ending = next;
    },
    chat: (next: 'sent' | 'failed' | 'timed_out') => {
      sending = next;
    },
  };
};

test('a wake that ends out of AI credits keeps the provider error, and the owner hears it once a day', async () => {
  const { agent, told, end, spans, clock, disk } = credited();
  end({ kind: 'failed', error: outOfCreditsWake });
  const first = await agent.wake(wakeContext());
  const second = await agent.wake(wakeContext());
  for (const woke of [first, second]) {
    expect(woke).toEqual({
      kind: 'failed',
      reason: 'credits',
      error: outOfCreditsWake,
    });
  }
  expect(told).toEqual([outOfCreditsLine]);
  expect(spans.at(-1)).toEqual({ 'agent.credits.told': 'already' });
  // What it told is bookkeeping in the budget's run bucket.
  expect(await disk.read(`${directory}/told-credits`)).toBe(
    '2026-11-09T15:00:00Z\n'
  );
  // The next day is news again.
  clock.advance(24 * 60 * 60 * 1000);
  await agent.wake(wakeContext());
  expect(told).toEqual([outOfCreditsLine, outOfCreditsLine]);
});

test('a line to the owner that failed is logged, and sent on the next such wake', async () => {
  const { agent, told, end, chat, logged, spans } = credited();
  end({ kind: 'failed', error: outOfCreditsWake });
  chat('failed');
  await agent.wake(wakeContext());
  expect(told).toEqual([]);
  expect(logged).toEqual([
    { credits_line: 'out', outcome: 'failed', error: 'TypeError' },
  ]);
  expect(spans[0]).toEqual({ 'agent.credits.told': 'failed' });
  chat('sent');
  await agent.wake(wakeContext());
  expect(told).toEqual([outOfCreditsLine]);
});

test('a line to the owner that timed out is kept as told, so a late send is never said twice', async () => {
  const { agent, told, end, chat, logged } = credited();
  end({ kind: 'failed', error: outOfCreditsWake });
  chat('timed_out');
  await agent.wake(wakeContext());
  chat('sent');
  await agent.wake(wakeContext());
  expect(told).toEqual([outOfCreditsLine]);
  expect(logged).toEqual([{ credits_line: 'out', outcome: 'timed_out' }]);
});

test('only the code means out of credits: other failures, and the prose alone, pass through', async () => {
  const { agent, told, end } = credited();
  for (const error of [
    'provider_error: 403 {"type":"error","error":{"type":"permission_error","message":"agent teammates are off"}}',
    "provider_error: 403 You've used this period's included AI. Add credits or turn on automatic reload to keep going.",
    'provider_error: not_out_of_ai_credits: lookalike',
  ]) {
    end({ kind: 'failed', error });
    expect(await agent.wake(wakeContext())).toEqual({ kind: 'failed', error });
  }
  end({ kind: 'done', reply: 'ok' });
  expect((await agent.wake(wakeContext())).kind).toBe('done');
  expect(told).toEqual([]);
});
