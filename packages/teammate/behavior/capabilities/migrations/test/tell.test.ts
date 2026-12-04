import { expect, test } from 'bun:test';
import type { Trace } from '../../../agent/trace.ts';
import { ownerTelling } from '../tell.ts';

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

test('answers made in one wake go to the owner as one DM, when the wake ends', async () => {
  const sent: string[] = [];
  const { spans, trace } = recording();
  const telling = ownerTelling({
    dm: async (text) => {
      sent.push(text);
    },
    trace,
    failed: async (error) => {
      throw error;
    },
    afterMs: 60_000,
  });

  await telling.during(async () => {
    telling.add({
      number: 3,
      title: 'Bring the starter files up to date',
      status: 'applied',
      text: 'I brought my README up to date.\n',
    });
    telling.add({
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
});

test('an answer made outside a wake goes a while after the last one', async () => {
  const sent: string[] = [];
  const { trace } = recording();
  const { promise: delivered, resolve } = Promise.withResolvers<void>();
  const telling = ownerTelling({
    dm: async (text) => {
      sent.push(text);
      resolve();
    },
    trace,
    failed: async (error) => {
      throw error;
    },
    afterMs: 1,
  });

  telling.add({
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

test("a DM that can't be sent is recorded, and the wake still ends", async () => {
  const failures: string[] = [];
  const { trace } = recording();
  const telling = ownerTelling({
    dm: async () => {
      throw new Error('chat is down');
    },
    trace,
    failed: async (error) => {
      failures.push(String(error));
    },
    afterMs: 60_000,
  });

  const woke = await telling.during(async () => {
    telling.add({
      number: 3,
      title: 'Bring the starter files up to date',
      status: 'applied',
      text: 'I brought my README up to date.',
    });
    return 'done';
  });

  expect(woke).toBe('done');
  expect(failures).toEqual(['Error: chat is down']);
});
