import { expect, test } from 'bun:test';
import type { Answer, HarnessPorts } from '../../context/harness.ts';
import { join, memoryDisk } from '../../context/test/fakes.ts';
import {
  fileRestoredCursor,
  type RestoredAnswer,
  readRestored,
  restoredPageSize,
  restoredSource,
  type UsageRestored,
} from '../restored.ts';

const event = (n: number): UsageRestored => ({
  id: `00000000-0000-4000-8000-00000000000${n}`,
  restoredAt: `2026-12-02T10:0${n}:00Z`,
  reason: 'credits_added',
  remaining: { minor: 1250, currency: 'USD' },
});

const relayed = (answer: (request: Request) => Response) => {
  const sent: Request[] = [];
  const ports: HarnessPorts = {
    relay: async () => ({ url: 'http://relay/', token: 'capability' }),
    fetch: async (request: Request) => {
      sent.push(request);
      return answer(request);
    },
    timeoutMs: 1_000,
    trace: (_name, run) => run({ set: () => {}, traceparent: () => undefined }),
  };
  return { sent, ports };
};

// What `POST /brain/teammate/usage-restored` in
// services/agent_harness_service answers: the contract in
// docs/design/agent-teammates.md.
test('the transitions are read after the cursor, through the relay', async () => {
  const { sent, ports } = relayed(() =>
    Response.json({
      events: [
        {
          id: event(1).id,
          restoredAt: '2026-12-02T10:01:00Z',
          reason: 'allowance_reset',
          remaining: null,
        },
      ],
    })
  );
  expect(await readRestored(ports, event(0).id)).toEqual({
    outcome: 'answered',
    value: {
      events: [
        {
          id: event(1).id,
          restoredAt: '2026-12-02T10:01:00Z',
          reason: 'allowance_reset',
          remaining: null,
        },
      ],
    },
  });
  const [request] = sent;
  expect(request?.url).toBe('http://relay/brain/teammate/usage-restored');
  expect(await request?.json()).toEqual({ after: event(0).id });
});

test('with no cursor it asks for everything', async () => {
  const { sent, ports } = relayed(() => Response.json({ events: [] }));
  await readRestored(ports, undefined);
  expect(await sent[0]?.json()).toEqual({ after: null });
});

test('a reason it does not know is malformed, never guessed', async () => {
  const { ports } = relayed(() =>
    Response.json({ events: [{ ...event(1), reason: 'limit_raised' }] })
  );
  expect(await readRestored(ports, undefined)).toEqual({
    outcome: 'malformed',
  });
});

test('the cursor is a file in the budget bucket', async () => {
  const disk = memoryDisk();
  const cursor = fileRestoredCursor({ disk, join, directory: 'run/budget' });
  expect(await cursor.read()).toBeUndefined();
  await cursor.write(event(1).id);
  expect(await cursor.read()).toBe(event(1).id);
  expect(disk.files.get('run/budget/restored-cursor')).toBe(`${event(1).id}\n`);
});

/**
 * A source over scripted answers. Each minute it waits is a promise the test
 * passes by hand (`minute`), so nothing here waits on time.
 */
const rig = (
  answers: Answer<RestoredAnswer>[],
  held: () => boolean = () => true
) => {
  const disk = memoryDisk();
  const cursor = fileRestoredCursor({ disk, join, directory: 'run/budget' });
  const asked: (string | undefined)[] = [];
  const logged: object[] = [];
  const waiting: (() => void)[] = [];
  let waited: (() => void) | undefined;
  const events = restoredSource({
    read: async (after) => {
      asked.push(after);
      return answers.shift() ?? { outcome: 'answered', value: { events: [] } };
    },
    cursor,
    held: async () => held(),
    sleep: () =>
      new Promise<void>((resolve) => {
        waiting.push(resolve);
        waited?.();
      }),
    log: async (entry) => void logged.push(entry),
  });
  /** Once the source waits a minute, lets the minute pass. */
  const minute = async (): Promise<void> => {
    if (waiting.length === 0)
      await new Promise<void>((resolve) => {
        waited = resolve;
      });
    waiting.shift()?.();
  };
  return {
    cursor,
    asked,
    logged,
    minute,
    iterator: events[Symbol.asyncIterator](),
  };
};

test('it asks at boot, hands each event on, and starts after the last handled', async () => {
  const { iterator, cursor, asked, minute } = rig([
    { outcome: 'answered', value: { events: [event(1), event(2)] } },
    { outcome: 'answered', value: { events: [event(3)] } },
  ]);
  expect((await iterator.next()).value).toEqual(event(1));
  await cursor.write(event(1).id);
  expect((await iterator.next()).value).toEqual(event(2));
  await cursor.write(event(2).id);
  const third = iterator.next();
  await minute();
  expect((await third).value).toEqual(event(3));
  expect(asked).toEqual([undefined, event(2).id]);
});

test('an event whose handler did not finish is asked for again before the rest', async () => {
  const { iterator, cursor, asked, minute } = rig([
    { outcome: 'answered', value: { events: [event(1), event(2)] } },
    { outcome: 'answered', value: { events: [event(1), event(2)] } },
  ]);
  expect((await iterator.next()).value).toEqual(event(1));
  // The handler failed: the cursor stays, so event 2 waits for the next read.
  const again = iterator.next();
  await minute();
  expect((await again).value).toEqual(event(1));
  await cursor.write(event(1).id);
  expect((await iterator.next()).value).toEqual(event(2));
  expect(asked).toEqual([undefined, undefined]);
});

test('a failed read is logged and tried again a minute later', async () => {
  const { iterator, logged, minute } = rig([
    { outcome: 'unreachable', error: 'TimeoutError' },
    { outcome: 'answered', value: { events: [event(1)] } },
  ]);
  const next = iterator.next();
  await minute();
  expect((await next).value).toEqual(event(1));
  expect(logged).toEqual([
    { usage_restored: 'unread', outcome: 'unreachable', error: 'TimeoutError' },
  ]);
});

test('after boot it asks only while something is held', async () => {
  let holding = false;
  const { iterator, asked, minute } = rig(
    [
      { outcome: 'answered', value: { events: [] } },
      { outcome: 'answered', value: { events: [event(1)] } },
    ],
    () => holding
  );
  const next = iterator.next();
  // Boot's read, then two minutes with nothing held: no more reads.
  await minute();
  await minute();
  await minute();
  expect(asked).toEqual([undefined]);
  holding = true;
  await minute();
  expect((await next).value).toEqual(event(1));
  expect(asked).toEqual([undefined, undefined]);
});

test('an event its handler did not finish keeps the reads going though nothing else is held', async () => {
  const { iterator, cursor, asked, minute } = rig(
    [
      { outcome: 'answered', value: { events: [event(1)] } },
      { outcome: 'answered', value: { events: [event(1)] } },
    ],
    () => false
  );
  expect((await iterator.next()).value).toEqual(event(1));
  const again = iterator.next();
  await minute();
  expect((await again).value).toEqual(event(1));
  await cursor.write(event(1).id);
  expect(asked).toEqual([undefined, undefined]);
});

test('after a full page it reads the next at once', async () => {
  const page = Array.from({ length: restoredPageSize }, (_, n) => ({
    ...event(1),
    id: `00000000-0000-4000-8000-${String(n).padStart(12, '0')}`,
  }));
  const last = page.at(-1);
  const { iterator, cursor, asked } = rig([
    { outcome: 'answered', value: { events: page } },
    { outcome: 'answered', value: { events: [event(2)] } },
  ]);
  for (const sent of page) {
    expect((await iterator.next()).value).toEqual(sent);
    await cursor.write(sent.id);
  }
  // No minute passes: the next page is read straight away.
  expect((await iterator.next()).value).toEqual(event(2));
  expect(asked).toEqual([undefined, last?.id]);
});
