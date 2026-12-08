import { expect, test } from 'bun:test';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import type { ContactContext, ContactPorts } from '../../approvals/contact.ts';
import { jobStore } from '../../jobs/store.ts';
import { answeringPost } from '../../later/context.ts';
import { later } from '../../later/index.ts';
import type { ChatContext } from '../context.ts';

// Everyone written to here is on the team: contact_outsider never applies.
const contact: ContactPorts = {
  team: async () => ({
    ids: new Set(['macro|owner@example.com', 'macro|eric@example.com']),
  }),
  mine: async () => new Set<string>(),
  mailedMe: async () => new Set(),
  others: async () => [],
  posted: async () => new Set(),
  useApproval: async () => false,
};

import { conversationChannel } from '../entry.ts';
import { dmOwner, dmPerson, postMessage, replyInThread } from '../index.ts';
import { type Body, textOf } from '../macro.ts';
import { AlreadyAnswered, receipts } from '../receipts.ts';

/**
 * One wake's processes over one disk: the agent's, which marks a reply run
 * before it runs, and its scripts', which know the wake by its id. What was
 * sent is recorded in `sent`.
 */
const wake = (options: { readonly failSends?: number } = {}) => {
  const disk = memoryDisk();
  const clock = fixedClock('2026-12-01T18:19:40Z');
  const store = (wakeId: string | undefined) =>
    receipts({
      disk,
      join,
      directory: 'run/chat/receipts',
      clock,
      wakeId,
      id: () => crypto.randomUUID(),
    });
  const sent: {
    channelId: string;
    root?: string;
    text: string;
    body?: Body;
  }[] = [];
  let failures = options.failSends ?? 0;
  const chat = {
    send: async (channelId: string, text: Body) => {
      if (failures > 0) {
        failures -= 1;
        throw new Error('502');
      }
      sent.push({ channelId, text: textOf(text), body: text });
      return { channelId, messageId: `p${sent.length}` };
    },
    reply: async (channelId: string, root: string, text: Body) => {
      sent.push({ channelId, root, text: textOf(text) });
      return { channelId, messageId: `p${sent.length}` };
    },
    // The owner's DM is dm1.
    dmChannel: async (userId: string) =>
      userId === 'macro|owner@example.com' ? 'dm1' : `dm-${userId}`,
  };
  // What a script's capabilities are given: chat, its wake's receipts, typing.
  const script = (wakeId: string) =>
    ({
      chat,
      receipts: store(wakeId),
      typing: { stop: async () => undefined },
      config: { owner: 'macro|owner@example.com' },
      contact,
    }) as unknown as ChatContext & ContactContext;
  return { disk, clock, store, sent, chat, script };
};

test("a reply run's second answer in a DM is refused, and nothing more is sent", async () => {
  const { store, sent, script } = wake();
  await store(undefined).replying('w1', 'dm1');

  await postMessage(script('w1'), { channelId: 'dm1', text: "It's done." });
  await expect(
    postMessage(script('w1'), {
      channelId: 'dm1',
      text: 'The Eric one is done.',
    })
  ).rejects.toBeInstanceOf(AlreadyAnswered);
  expect(sent.map(({ text }) => text)).toEqual(["It's done."]);
});

test('of two scripts of one reply run answering at once, exactly one posts', async () => {
  const { store, sent, script } = wake();
  await store(undefined).replying('w1', 'dm1');

  const results = await Promise.allSettled([
    postMessage(script('w1'), { channelId: 'dm1', text: 'one' }),
    postMessage(script('w1'), { channelId: 'dm1', text: 'two' }),
  ]);
  expect(results.filter(({ status }) => status === 'fulfilled')).toHaveLength(
    1
  );
  expect(sent).toHaveLength(1);
});

test('a send that failed can be tried again', async () => {
  const { store, sent, script } = wake({ failSends: 1 });
  await store(undefined).replying('w1', 'dm1');

  await expect(
    postMessage(script('w1'), { channelId: 'dm1', text: 'hi' })
  ).rejects.toThrow('502');
  await postMessage(script('w1'), { channelId: 'dm1', text: 'hi' });
  expect(sent.map(({ text }) => text)).toEqual(['hi']);
});

test('in a channel a reply run answers each thread once', async () => {
  const { store, sent, script } = wake();
  await store(undefined).replying('w1', 'team');

  await replyInThread(script('w1'), {
    channelId: 'team',
    root: 'r1',
    text: 'a',
  });
  await replyInThread(script('w1'), {
    channelId: 'team',
    root: 'r2',
    text: 'b',
  });
  await expect(
    replyInThread(script('w1'), { channelId: 'team', root: 'r1', text: 'c' })
  ).rejects.toBeInstanceOf(AlreadyAnswered);
  expect(sent.map(({ text }) => text)).toEqual(['a', 'b']);
});

test("a task's run, and a reply run posting somewhere else, post as often as they need", async () => {
  const { store, sent, script } = wake();
  await store(undefined).replying('w1', 'dm1');

  // A task's run is no reply run: its reports all go.
  await postMessage(script('task'), { channelId: 'dm1', text: 'blocked' });
  await postMessage(script('task'), { channelId: 'dm1', text: 'done' });
  // The reply run's conversation is dm1; another channel isn't its answer.
  await postMessage(script('w1'), { channelId: 'other', text: 'fyi' });
  await postMessage(script('w1'), { channelId: 'other', text: 'fyi again' });
  expect(sent).toHaveLength(4);
});

const handOver = (options: { readonly answeredFirst: boolean }) => async () => {
  const { disk, clock, store, sent, chat, script } = wake();
  await store(undefined).replying('w1', 'dm1');
  const jobs = jobStore({
    disk,
    join,
    directory: 'state/jobs',
    locks: 'run/jobs',
    lock: async () => ({ release: () => {} }),
  });
  const work = later({
    jobs,
    clock,
    id: () => 'j1',
    post: answeringPost(chat, store('w1')),
  });
  if (options.answeredFirst) {
    await postMessage(script('w1'), {
      channelId: 'dm1',
      text: 'On it, looking now.',
    });
    const handed = await work.start({
      task: 'introduce me to Eric',
      label: 'intro',
      channelId: 'dm1',
      ack: "On it: I'll make the channel.",
    });
    // The task is saved; its acknowledgement isn't posted a second time.
    expect(handed.ack).toBe('none');
    expect(sent.map(({ text }) => text)).toEqual(['On it, looking now.']);
    expect((await jobs.list()).digests.map(({ id }) => id)).toEqual(['j1']);
  } else {
    const handed = await work.start({
      task: 'introduce me to Eric',
      label: 'intro',
      channelId: 'dm1',
      ack: "On it: I'll make the channel.",
    });
    expect(handed.ack).toBe('posted');
    await expect(
      postMessage(script('w1'), {
        channelId: 'dm1',
        text: 'On it, looking now.',
      })
    ).rejects.toBeInstanceOf(AlreadyAnswered);
    expect(sent.map(({ text }) => text)).toEqual([
      "On it: I'll make the channel.",
    ]);
  }
};

test(
  "a hand-over's acknowledgement is the run's one answer: a post after it is refused",
  handOver({ answeredFirst: false })
);

test(
  'a run that answered itself hands over without a second acknowledgement',
  handOver({ answeredFirst: true })
);

test("only a reply run's wake is marked, with the conversation it answers", () => {
  expect(
    conversationChannel({
      name: 'conversations',
      payload: { channelId: 'dm1', channel: 'Ada', messages: [] },
    })
  ).toBe('dm1');
  expect(
    conversationChannel({ name: 'later', payload: { channelId: 'dm1' } })
  ).toBeUndefined();
});

test('a disk that cannot claim lets the answer go, as an unmarked run does', async () => {
  const { disk, store, sent, chat } = wake();
  await store(undefined).replying('w1', 'dm1');
  const broken = receipts({
    disk: {
      ...disk,
      create: async () => {
        throw new Error('EIO');
      },
    },
    join,
    directory: 'run/chat/receipts',
    clock: fixedClock('2026-12-01T18:19:40Z'),
    wakeId: 'w1',
    id: () => crypto.randomUUID(),
  });
  await postMessage(
    {
      chat,
      receipts: broken,
      typing: { stop: async () => undefined },
      contact,
    } as unknown as ChatContext & ContactContext,
    { channelId: 'dm1', text: 'hi' }
  );
  expect(sent.map(({ text }) => text)).toEqual(['hi']);
});

test('a DM to the person the run is answering is that one answer too', async () => {
  const { store, sent, script } = wake();
  await store(undefined).replying('w1', 'dm1');

  await postMessage(script('w1'), { channelId: 'dm1', text: 'Done.' });
  await expect(
    dmOwner(script('w1'), { text: 'Also, the Slack token…' })
  ).rejects.toBeInstanceOf(AlreadyAnswered);
  // Someone else's DM isn't this conversation.
  await dmPerson(script('w1'), {
    userId: 'macro|eric@example.com',
    text: 'Hi Eric',
  });
  expect(sent.map(({ channelId }) => channelId)).toEqual([
    'dm1',
    'dm-macro|eric@example.com',
  ]);
});

test('a mark that cannot be read lets the answer go, as an unmarked run does', async () => {
  const { disk, sent, chat } = wake();
  const unreadable = receipts({
    disk: {
      ...disk,
      read: async () => {
        throw new Error('EIO');
      },
    },
    join,
    directory: 'run/chat/receipts',
    clock: fixedClock('2026-12-01T18:19:40Z'),
    wakeId: 'w1',
    id: () => crypto.randomUUID(),
  });
  await postMessage(
    {
      chat,
      receipts: unreadable,
      typing: { stop: async () => undefined },
      contact,
    } as unknown as ChatContext & ContactContext,
    { channelId: 'dm1', text: 'hi' }
  );
  expect(sent.map(({ text }) => text)).toEqual(['hi']);
});

test("a message made with the SDK's msg goes out with its chips and their mentions as they are", async () => {
  const { sent, script } = wake();
  // What msg`Found it: ${card(thread)} for ${lee}` makes.
  const body = {
    content:
      'Found it: <m-document-card>{"documentId":"thread-1","documentName":"","blockName":"email"}</m-document-card> for <m-user-mention>{"userId":"macro|lee@example.com"}</m-user-mention>',
    mentions: [{ entity_type: 'user', entity_id: 'macro|lee@example.com' }],
  };
  await postMessage(script(crypto.randomUUID()), {
    channelId: 'c1',
    text: body,
  });
  expect(sent).toEqual([{ channelId: 'c1', text: body.content, body }]);
});

test('a msg whose content is empty is refused like an empty text', async () => {
  const { sent, script } = wake();
  await expect(
    postMessage(script(crypto.randomUUID()), {
      channelId: 'c1',
      text: { content: '  ', mentions: [] },
    })
  ).rejects.toThrow('text: empty message');
  expect(sent).toEqual([]);
});
