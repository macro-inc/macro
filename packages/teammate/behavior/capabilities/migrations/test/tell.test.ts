import { afterEach, expect, test } from 'bun:test';
import { appendFile, mkdtemp, readdir, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { Trace } from '../../../agent/trace.ts';
import { ownerTelling } from '../tell.ts';

const made: string[] = [];
afterEach(async () => {
  for (const directory of made.splice(0))
    await rm(directory, { recursive: true, force: true });
});

/** An outbox in a directory of its own, which doesn't exist yet. */
const outboxFile = async (): Promise<string> => {
  const directory = await mkdtemp(join(tmpdir(), 'teammate-tell-'));
  made.push(directory);
  return join(directory, 'run', 'migrations', 'tell-owner.jsonl');
};

/** A trace that keeps what each span set. */
const recording = () => {
  const spans: { name: string; fields: Record<string, unknown> }[] = [];
  const trace: Trace = (name, run) => {
    const fields: Record<string, unknown> = {};
    spans.push({ name, fields });
    return run({
      set: (key, value) => {
        fields[key] = value;
      },
      traceparent: () => undefined,
    });
  };
  return { spans, trace };
};

const neverFails = async (error: unknown) => {
  throw error;
};

test('answers made in one wake go to the owner as one DM, when the wake ends', async () => {
  const sent: string[] = [];
  const { spans, trace } = recording();
  const outbox = await outboxFile();
  const telling = ownerTelling({
    outbox,
    dm: async (text) => {
      sent.push(text);
    },
    trace,
    failed: neverFails,
    afterMs: 60_000,
  });

  await telling.during(async () => {
    await telling.add({
      number: 3,
      title: 'Bring the starter files up to date',
      status: 'applied',
      text: 'I brought my README up to date.\n',
    });
    await telling.add({
      number: 4,
      title: 'Move the call log',
      status: 'declined',
      text: 'My owner keeps it where it is.',
    });
    expect(sent).toEqual([]);
  });

  expect(sent).toEqual([
    'I answered changes Macro suggested for my own repository, without asking you first:\n\nMigration 03, "Bring the starter files up to date": I brought my README up to date.\n\nMigration 04, "Move the call log": I declined it. My owner keeps it where it is.',
  ]);
  expect(spans).toEqual([
    {
      name: 'agent.migration.tell_owner',
      fields: { 'agent.migration.told': 2, 'agent.migration.numbers': '3,4' },
    },
  ]);
  await telling.flush();
  expect(sent.length).toBe(1);
  // Nothing is left behind once the DM went.
  expect(await readdir(join(outbox, '..'))).toEqual([]);
});

test('an answer made outside a wake goes a while after the last one', async () => {
  const sent: string[] = [];
  const { trace } = recording();
  const { promise: delivered, resolve } = Promise.withResolvers<void>();
  const telling = ownerTelling({
    outbox: await outboxFile(),
    dm: async (text) => {
      sent.push(text);
      resolve();
    },
    trace,
    failed: neverFails,
    afterMs: 1,
  });

  await telling.add({
    number: 3,
    title: 'Bring the starter files up to date',
    status: 'adapted',
    text: 'I brought my README up to date.',
  });
  await delivered;

  expect(sent).toEqual([
    'I answered a change Macro suggested for my own repository, without asking you first:\n\nMigration 03, "Bring the starter files up to date": I brought my README up to date.',
  ]);
});

test("a DM that can't be sent is recorded, the wake still ends, and the next send carries it", async () => {
  const failures: string[] = [];
  const sent: string[] = [];
  let down = true;
  const { trace } = recording();
  const telling = ownerTelling({
    outbox: await outboxFile(),
    dm: async (text) => {
      if (down) throw new Error('chat is down');
      sent.push(text);
    },
    trace,
    failed: async (error) => {
      failures.push(String(error));
    },
    afterMs: 60_000,
  });

  const woke = await telling.during(async () => {
    await telling.add({
      number: 3,
      title: 'Bring the starter files up to date',
      status: 'applied',
      text: 'I brought my README up to date.',
    });
    return 'done';
  });
  expect(woke).toBe('done');
  expect(failures).toEqual(['Error: chat is down']);

  down = false;
  await telling.during(async () => {
    await telling.add({
      number: 4,
      title: 'Move the call log',
      status: 'applied',
      text: 'I moved the call log.',
    });
  });

  expect(sent).toEqual([
    'I answered changes Macro suggested for my own repository, without asking you first:\n\nMigration 03, "Bring the starter files up to date": I brought my README up to date.\n\nMigration 04, "Move the call log": I moved the call log.',
  ]);
});

test('a line a stopped process cut short is dropped, and the rest still goes', async () => {
  const sent: string[] = [];
  const { trace } = recording();
  const outbox = await outboxFile();
  const telling = ownerTelling({
    outbox,
    dm: async (text) => {
      sent.push(text);
    },
    trace,
    failed: neverFails,
    afterMs: 60_000,
  });
  await telling.add({
    number: 3,
    title: 'Bring the starter files up to date',
    status: 'applied',
    text: 'I brought my README up to date.',
  });
  await appendFile(outbox, '{"number": 4, "tit');

  await telling.flush();

  expect(sent).toEqual([
    'I answered a change Macro suggested for my own repository, without asking you first:\n\nMigration 03, "Bring the starter files up to date": I brought my README up to date.',
  ]);
});
