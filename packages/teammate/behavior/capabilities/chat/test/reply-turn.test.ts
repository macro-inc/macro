import { expect, test } from 'bun:test';
import type { Woke } from '@macro-inc/muppet/core/agent';
import { passthrough } from '../../../agent/claude.ts';
import { wakes } from '../../../agent/wakes.ts';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import { replyTurn } from '../../../events/handlers/chat.ts';
import type { Conversation, Queued } from '../entry.ts';
import { receipts } from '../receipts.ts';

const message: Queued = {
  id: 'm1',
  root: 'm1',
  thread: null,
  dm: true,
  from: 'Ada',
  sender_id: 'macro|ada@example.com',
  at: '2026-11-30T20:59:17Z',
  text: 'what is going on',
  channel_id: 'dm1',
  channel: 'Ada',
  mentioned: false,
  p: {},
};

/**
 * A reply turn over real receipts on a memory disk. `send` is what the
 * wake's scripts do: each runs as its own process would, with the wake's
 * id. Another wake, posting in the same DM at the same time, is `other`.
 */
const turn = async ({
  woke,
  send,
  messages = [message],
}: {
  readonly woke: Woke;
  readonly send: (
    mine: ReturnType<typeof receipts>,
    other: ReturnType<typeof receipts>
  ) => Promise<void>;
  readonly messages?: readonly Queued[];
}) => {
  const disk = memoryDisk();
  const clock = fixedClock('2026-11-30T20:59:30Z');
  const store = (wakeId: string | undefined) =>
    receipts({
      disk,
      join,
      directory: 'run/chat/receipts',
      clock,
      wakeId,
      id: () => crypto.randomUUID(),
    });
  const registry = wakes();
  const conversation: Conversation = {
    channelId: 'dm1',
    channel: 'Ada',
    messages: [...messages],
  };
  const rescued: Conversation[] = [];
  const answered: string[] = [];
  const attributes: Record<string, unknown> = {};
  await replyTurn(conversation, 'answer', {
    typing: { stop: async () => undefined },
    history: {
      answered: async (_channel, ids) => void answered.push(...ids),
    },
    unanswered: { push: async (pushed) => void rescued.push(pushed) },
    receipts: store(undefined),
    wakes: registry,
    log: { event: async () => undefined },
    clock,
    trace: (name, run) =>
      passthrough(name, (span) =>
        run({
          ...span,
          set: (key, value) => {
            attributes[key] = value;
          },
        })
      ),
    wake: async () => {
      registry.started({ name: 'conversations', payload: conversation }, 'w1');
      clock.advance(4_000);
      await send(store('w1'), store('w2'));
      return woke;
    },
  });
  return { rescued, answered, attributes, disk };
};

test("a reply its own wake posted is read back from the wake's receipt", async () => {
  const { rescued, answered, attributes, disk } = await turn({
    woke: { kind: 'done', reply: 'replied' },
    send: (mine) =>
      mine.record({ kind: 'post', channelId: 'dm1', messageId: 'p1' }),
  });
  expect(rescued).toEqual([]);
  expect(answered).toEqual(['m1']);
  expect(attributes['chat.turn.result']).toBe('posted');
  expect(attributes['chat.turn.delivery']).toBe('posted');
  expect(attributes['chat.turn.first_reply_ms']).toBe(4_000);
  // Read, then forgotten.
  expect([...disk.files.keys()]).toEqual([]);
});

test('a DM left with nothing sent is answered by a run of its own, even when another wake posted in the DM meanwhile', async () => {
  const { rescued, answered, attributes } = await turn({
    woke: { kind: 'done', reply: 'skipped' },
    send: (_mine, other) =>
      other.record({
        kind: 'post',
        channelId: 'dm1',
        messageId: 'task-report',
      }),
  });
  expect(rescued.map(({ channelId }) => channelId)).toEqual(['dm1']);
  // Still waiting: the rescue forgets it once its task is saved.
  expect(answered).toEqual([]);
  expect(attributes['chat.turn.result']).toBe('not_posted');
  expect(attributes['chat.turn.rescued']).toBe(true);
});

test('a reaction answers; a failed run that already replied is not answered twice', async () => {
  const reacted = await turn({
    woke: { kind: 'done', reply: 'ack' },
    send: (mine) =>
      mine.record({ kind: 'reaction', channelId: 'dm1', messageId: 'm1' }),
  });
  expect(reacted.attributes['chat.turn.delivery']).toBe('reacted');
  expect(reacted.rescued).toEqual([]);

  const failed = await turn({
    woke: { kind: 'failed', error: 'timed out after 300000ms' },
    send: (mine) =>
      mine.record({ kind: 'post', channelId: 'dm1', messageId: 'p1' }),
  });
  expect(failed.rescued).toEqual([]);
});

test('a run that skipped a channel message nobody asked it directly is left alone', async () => {
  const { rescued } = await turn({
    woke: { kind: 'done', reply: 'not for me' },
    send: async () => undefined,
    messages: [{ ...message, dm: false, mentioned: false }],
  });
  expect(rescued).toEqual([]);
});

test('outside a wake, a send leaves no receipt', async () => {
  const disk = memoryDisk();
  const store = receipts({
    disk,
    join,
    directory: 'run/chat/receipts',
    clock: fixedClock('2026-11-30T20:59:30Z'),
    wakeId: undefined,
    id: () => 'r1',
  });
  await store.record({ kind: 'post', channelId: 'dm1', messageId: 'p1' });
  expect(disk.files.size).toBe(0);
});

test("a wake's receipts nobody read back are swept once a day old; newer ones stay", async () => {
  const disk = memoryDisk();
  const clock = fixedClock('2026-11-30T20:00:00Z');
  const store = (wakeId: string | undefined) =>
    receipts({
      disk,
      join,
      directory: 'run/chat/receipts',
      clock,
      wakeId,
      id: () => crypto.randomUUID(),
    });
  await store('old').record({ kind: 'post', channelId: 'c', messageId: '1' });
  clock.advance(25 * 3_600_000);
  await store('new').record({ kind: 'post', channelId: 'c', messageId: '2' });
  await store(undefined).sweep(clock.now().subtract({ hours: 24 }));
  expect(await store(undefined).of('old')).toEqual([]);
  expect(await store(undefined).of('new')).toHaveLength(1);
});

test('a wake folder with no receipt yet, perhaps one being written, is never swept; one a crash left is, once old', async () => {
  const disk = memoryDisk();
  const clock = fixedClock('2026-11-30T20:00:00Z');
  await disk.write('run/chat/receipts/writing/.tmp-1', '');
  await disk.write('run/chat/receipts/crashed/.tmp-2', '');
  const store = receipts({
    disk: {
      ...disk,
      // The memory disk says every file was written long ago; this one is new.
      modified: async (path) =>
        path.includes('/writing/') ? clock.now() : disk.modified(path),
    },
    join,
    directory: 'run/chat/receipts',
    clock,
    wakeId: undefined,
    id: () => crypto.randomUUID(),
  });
  await store.sweep(clock.now().subtract({ hours: 24 }));
  expect([...disk.files.keys()]).toEqual(['run/chat/receipts/writing/.tmp-1']);
});
