import { expect, test } from 'bun:test';
import type { SessionEntry } from '@earendil-works/pi-coding-agent';
import { effectLedger, relayedEffects } from '../effects.ts';

/** A session as effects see it: an id and its custom entries. */
const session = () => {
  const entries: SessionEntry[] = [];
  return {
    entries,
    getSessionId: () => 'session-1',
    getEntries: () => entries,
    appendCustomEntry: (customType: string, data?: unknown) => {
      const id = `e${entries.length}`;
      entries.push({
        type: 'custom',
        customType,
        data,
        id,
        parentId: null,
        timestamp: '2026-12-01T00:00:00Z',
      });
      return id;
    },
  };
};

const send = (sent: string[]) => ({
  effect: 'chat.send',
  target: 'c1',
  content: 'the report is done',
  act: async (actionId: string | undefined) => {
    sent.push(actionId ?? 'none');
    return { made: { messageId: `m${sent.length}` }, ref: `m${sent.length}` };
  },
  again: (ref: string) => ({ messageId: ref }),
});

test("a script's send is recorded as started, then committed with what it made, in its run's session", async () => {
  const ledger = effectLedger();
  const run = session();
  ledger.attach('wake-1', run);
  const effects = relayedEffects({
    relay: { url: 'http://relay', token: 't' },
    wakeId: 'wake-1',
    invocationId: 'call-1',
    fetch: ledger.serve,
  });
  const sent: string[] = [];
  expect(await effects.run(send(sent))).toEqual({ messageId: 'm1' });
  const [actionId] = sent;
  expect(actionId).toMatch(/^[0-9a-f]{64}$/);
  expect(run.entries.map(({ type, ...entry }) => entry)).toMatchObject([
    {
      customType: 'macro.effect',
      data: {
        actionId,
        toolCallId: 'call-1',
        effect: 'chat.send',
        target: 'c1',
        phase: 'started',
      },
    },
    {
      customType: 'macro.effect',
      data: { actionId, phase: 'committed', ref: 'm1' },
    },
  ]);
});

test('the same send asked again in the same session, by a later call, gets what it made the first time', async () => {
  const ledger = effectLedger();
  const run = session();
  ledger.attach('wake-1', run);
  const sent: string[] = [];
  const first = relayedEffects({
    relay: { url: 'http://relay', token: 't' },
    wakeId: 'wake-1',
    invocationId: 'call-1',
    fetch: ledger.serve,
  });
  await first.run(send(sent));
  const resumed = relayedEffects({
    relay: { url: 'http://relay', token: 't' },
    wakeId: 'wake-1',
    invocationId: 'call-7',
    fetch: ledger.serve,
  });
  expect(await resumed.run(send(sent))).toEqual({ messageId: 'm1' });
  expect(sent).toHaveLength(1);
});

test('a script whose run has ended acts unrecorded', async () => {
  const ledger = effectLedger();
  const sent: string[] = [];
  const effects = relayedEffects({
    relay: { url: 'http://relay', token: 't' },
    wakeId: 'gone',
    invocationId: 'call-1',
    fetch: ledger.serve,
  });
  expect(await effects.run(send(sent))).toEqual({ messageId: 'm1' });
  expect(sent).toEqual(['none']);
});
