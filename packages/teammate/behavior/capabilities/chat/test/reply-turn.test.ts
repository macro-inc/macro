import { expect, test } from 'bun:test';
import type { Woke } from '@macro-inc/muppet/core/agent';
import { filePausedReplies, pausedLine } from '../../../agent/paused.ts';
import { passthrough } from '../../../agent/trace.ts';
import { wakes } from '../../../agent/wakes.ts';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import { replyTurn, startTyping } from '../../../events/handlers/chat.ts';
import { readBehavior } from '../../settings/registry.ts';
import type { Conversation, Queued } from '../entry.ts';
import { receipts } from '../receipts.ts';

/** The teammate's owner, as a message's sender id names them. */
const owner = 'macro|owner@example.com';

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
  disk = memoryDisk(),
  at = '2026-11-30T20:59:30Z',
  posted = [],
  postFails = false,
}: {
  readonly woke: Woke;
  readonly send: (
    mine: ReturnType<typeof receipts>,
    other: ReturnType<typeof receipts>
  ) => Promise<void>;
  readonly messages?: readonly Queued[];
  readonly disk?: ReturnType<typeof memoryDisk>;
  /** When the run ends: the owner's day the paused line is kept by. */
  readonly at?: string;
  /** What the paused line posted: channel, thread, text. */
  readonly posted?: unknown[];
  readonly postFails?: boolean;
}) => {
  const clock = fixedClock(at);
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
  const last = messages.at(-1) ?? message;
  const conversation: Conversation = {
    channelId: last.channel_id,
    channel: last.channel,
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
    paused: {
      ...filePausedReplies({ disk, join, directory: 'run/budget' }),
      chat: {
        send: async (channelId, text) => {
          if (postFails) throw new TypeError('chat is down');
          posted.push({ channelId, text });
          return { channelId, messageId: 'p' };
        },
        reply: async (channelId, root, text) => {
          if (postFails) throw new TypeError('chat is down');
          posted.push({ channelId, root, text });
          return { channelId, messageId: 'p' };
        },
      },
      log: { event: async () => undefined },
      clock,
      timeZone: 'UTC',
      owner,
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
    woke: {
      kind: 'failed',
      reason: 'timed_out',
      error: 'timed out after 300000ms',
    },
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

/** A reply run whose wake ended out of AI credits, as `budgeted` ends it. */
const outOfCredits: Woke = {
  kind: 'failed',
  reason: 'credits',
  error:
    'provider_error: 403 {"error":{"message":"out_of_ai_credits: Add credits to keep going."}}',
};
const nothingSent = async () => undefined;

test('a DM while out of AI credits hears the paused line once a day, and stays waiting', async () => {
  const disk = memoryDisk();
  const posted: unknown[] = [];
  const first = await turn({
    woke: outOfCredits,
    send: nothingSent,
    disk,
    posted,
  });
  expect(posted).toEqual([{ channelId: 'dm1', text: pausedLine }]);
  expect(pausedLine).toBe(
    "I'm paused: my owner is out of AI credits. I'll pick this up once they add credits."
  );
  expect(first.attributes['chat.turn.paused']).toBe('sent');
  // Still waiting: a rescue answers it.
  expect(first.rescued.map(({ channelId }) => channelId)).toEqual(['dm1']);
  const second = await turn({
    woke: outOfCredits,
    send: nothingSent,
    disk,
    posted,
  });
  expect(posted).toHaveLength(1);
  expect(second.attributes['chat.turn.paused']).toBe('already');
  // The owner's next day is news again.
  await turn({
    woke: outOfCredits,
    send: nothingSent,
    disk,
    at: '2026-12-01T09:00:00Z',
    posted,
  });
  expect(posted).toHaveLength(2);
});

test('a mention while out of AI credits hears it in its own channel and thread, once', async () => {
  const disk = memoryDisk();
  const posted: unknown[] = [];
  const mention: Queued = {
    ...message,
    id: 'm2',
    root: 'm2',
    dm: false,
    mentioned: true,
    channel_id: 'team',
    channel: 'Team',
  };
  const again = () =>
    turn({
      woke: outOfCredits,
      send: nothingSent,
      messages: [mention],
      disk,
      posted,
    });
  await again();
  await again();
  expect(posted).toEqual([{ channelId: 'team', root: 'm2', text: pausedLine }]);
});

test("the owner's own DM gets no paused line: the owner's line already says so", async () => {
  const posted: unknown[] = [];
  const fromOwner = await turn({
    woke: outOfCredits,
    send: nothingSent,
    messages: [{ ...message, sender_id: owner }],
    posted,
  });
  expect(fromOwner.attributes['chat.turn.paused']).toBe('owner');
  expect(posted).toEqual([]);
});

test('a run that replied before its credits ran out gets no paused line', async () => {
  const posted: unknown[] = [];
  const replied = await turn({
    woke: outOfCredits,
    send: (mine) =>
      mine.record({ kind: 'post', channelId: 'dm1', messageId: 'p1' }),
    posted,
  });
  expect(replied.attributes['chat.turn.paused']).toBe('answered');
  expect(posted).toEqual([]);
});

test('a wake the daily cap refused gets no paused line', async () => {
  const posted: unknown[] = [];
  const capped = await turn({
    woke: {
      kind: 'failed',
      error:
        "budget (already told): I've spent $50.00 today, which reaches my daily cap of $50.00 (budgetUsdPerDay in agent.json), so I won't wake again until midnight (UTC).",
    },
    send: nothingSent,
    posted,
  });
  expect(capped.attributes['chat.turn.paused']).toBe('not_paused');
  expect(posted).toEqual([]);
});

test('no paused line for a message nobody asked the agent directly, for another failure, or when the send fails', async () => {
  const posted: unknown[] = [];
  const overheard = await turn({
    woke: outOfCredits,
    send: nothingSent,
    messages: [{ ...message, dm: false, mentioned: false }],
    posted,
  });
  expect(overheard.attributes['chat.turn.paused']).toBe('no_person');
  const failed = await turn({
    woke: { kind: 'failed', reason: 'timed_out', error: 'timed out after 5ms' },
    send: nothingSent,
    posted,
  });
  expect(failed.attributes['chat.turn.paused']).toBe('not_paused');
  expect(posted).toEqual([]);
  // A send that fails isn't recorded: the next such run tries again.
  const disk = memoryDisk();
  const down = await turn({
    woke: outOfCredits,
    send: nothingSent,
    disk,
    postFails: true,
  });
  expect(down.attributes['chat.turn.paused']).toBe('failed');
  await turn({ woke: outOfCredits, send: nothingSent, disk, posted });
  expect(posted).toHaveLength(1);
});

test('with showTyping off in config/behavior.json the reply starts no typing indicator; by default it does', async () => {
  const started: (readonly [string, string | undefined])[] = [];
  const typing = {
    start: (channelId: string, root?: string) => {
      started.push([channelId, root]);
    },
  };
  const settingsFrom = (text: string | undefined) => ({
    read: () =>
      readBehavior({
        read: async (path) =>
          path === '/agent/config/behavior.json' ? text : undefined,
        root: '/agent',
      }),
  });

  await startTyping('dm1', undefined, {
    typing,
    behaviorSettings: settingsFrom('{ "showTyping": false }'),
  });
  expect(started).toEqual([]);

  await startTyping('c1', 'm1', {
    typing,
    behaviorSettings: settingsFrom(undefined),
  });
  expect(started).toEqual([['c1', 'm1']]);
});
