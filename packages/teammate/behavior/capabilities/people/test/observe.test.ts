// Every interaction makes the person's entry and counts it, with no model: a reply, a failed reply run, any call, mail.
import { expect, test } from 'bun:test';
import { wakes } from '../../../agent/wakes.ts';
import { seeSender } from '../../../events/handlers/mailbox.ts';
import {
  appraiseAfter,
  appraiseFailed,
} from '../../../events/handlers/people.ts';
import type { MailWithBody } from '../../mailbox/macro.ts';
import { fromHeader, mailSaid } from '../../mailbox/people.ts';
import { appraiseCall } from '../index.ts';
import { peoplePort } from '../keep.ts';
import { touched } from '../store.ts';
import { ada, ago, clock, kept, said, who } from './fakes.ts';

const bo = 'macro|bo@example.com';

/** The area over memory, with a model that counts how often it is asked. */
const counting = (answer = '{}') => {
  const asked: string[] = [];
  const area = kept({
    ask: async (prompt) => {
      asked.push(prompt);
      return answer;
    },
  });
  return {
    ...area,
    asked,
    people: peoplePort(area.keeping, { log: area.log, stream: 'people' }),
  };
};

/** Waits for work the port started and didn't wait on. */
const until = async (done: () => Promise<boolean>): Promise<void> => {
  for (let turn = 0; turn < 200 && !(await done()); turn += 1)
    await new Promise<void>((resolve) => setImmediate(resolve));
};

const reply = (text: string) => ({
  wake: {
    event: {
      name: 'conversations',
      payload: {
        channelId: 'c',
        channel: 'general',
        messages: [
          {
            ...said('m', ada, text),
            root: null,
            thread: null,
            dm: false,
            channel_id: 'c',
            channel: 'general',
            mentioned: true,
            p: {},
          },
        ],
      },
    },
    request: '',
  },
});

test('seen counts every interaction and keeps the first and last of them', () => {
  const once = touched(
    { id: ada, name: 'Ada', events: [], details: [] },
    ago(2)
  );
  expect(once.seen).toEqual({ first: ago(2), last: ago(2), count: 1 });
  // One read late, out of order, moves neither end the wrong way.
  expect(touched(touched(once, ago(0)), ago(3)).seen).toEqual({
    first: ago(3),
    last: ago(0),
    count: 3,
  });
});

test('a chat reply: someone who only said "ok" still gets an entry, with no model', async () => {
  const { people, store, asked, entries } = counting();
  await appraiseAfter(reply('ok'), { people, wakes: wakes() });
  await until(async () => (await store.load(ada)) !== undefined);
  expect(await store.load(ada)).toMatchObject({
    name: 'A',
    seen: { count: 1 },
    events: [],
  });
  expect(asked).toEqual([]);
  expect(entries.map(({ entry }) => entry)).toEqual([
    { seen: ada, where: 'c' },
  ]);
});

test('a reply run that failed: the people who talked to the agent still did', async () => {
  const { people, store } = counting();
  const failure = { kind: 'wake' as const, ...reply('ok'), error: 'boom' };
  await appraiseFailed(failure, { people, wakes: wakes() });
  await until(async () => (await store.load(ada)) !== undefined);
  expect((await store.load(ada))?.seen?.count).toBe(1);
  // A handler that threw had nobody talking to the agent.
  await appraiseFailed({ kind: 'handler' }, { people, wakes: wakes() });
  await until(async () => false);
  expect((await store.load(ada))?.seen?.count).toBe(1);
});

test("a group call: everyone heard is seen; each person's own listener's lines are appraised under them, as shared", async () => {
  const answer = JSON.stringify({
    events: [
      { message_id: 'call-1:2', act: 'kept_word', importance: 2, note: 'x' },
      // The main session's line: not read, so not something the model may cite.
      { message_id: 'call-1:1', act: 'helped', importance: 2, note: 'y' },
    ],
    details: [],
  });
  const { keeping, store, asked } = counting(answer);
  const line = (speaker: string, t: number, text: string, by?: string) => ({
    t,
    type: 'turn.heard',
    who: speaker,
    text,
    ...(by === undefined ? {} : { by }),
  });
  await appraiseCall(
    { keeping, clock },
    {
      callId: 'call-1',
      events: [
        line(ada, 1, 'I sent the deck over this morning.'),
        line(bo, 2, 'And I will review it by Friday, as promised.', 'ear'),
        { t: 3, type: 'brain.text', text: 'Thanks, both.' },
      ],
    }
  );
  expect((await store.load(ada))?.seen?.count).toBe(1);
  expect((await store.load(ada))?.events).toEqual([]);
  expect((await store.load(bo))?.seen?.count).toBe(1);
  expect((await store.load(bo))?.events).toEqual([
    expect.objectContaining({ act: 'kept_word', private: false }),
  ]);
  // A Macro id is no name: the record keeps the address part, never `macro|`.
  expect((await store.load(bo))?.name).toBe('bo@example.com');
  // The appraisal, then Bo's reflection: Bo moved.
  expect(asked).toHaveLength(2);
  expect(asked[0]).not.toContain('"id":"call-1:1"');
});

test('a 1:1 call too short to read still counts, with no model', async () => {
  const { keeping, store, asked } = counting();
  await appraiseCall(
    { keeping, clock },
    {
      callId: 'call-2',
      channelId: 'dm-1',
      events: [{ t: 1, type: 'turn.heard', who: ada, text: 'hi' }],
    }
  );
  expect((await store.load(ada))?.seen?.count).toBe(1);
  expect(asked).toEqual([]);
});

const mail = (over: Partial<MailWithBody> = {}): MailWithBody => ({
  id: 'mail-1',
  direction: 'inbound',
  threadId: 'thread-1',
  at: ago(0),
  injectionRisk: 'none',
  untrusted: {
    from: 'Ada Lovelace <Ada@Example.com>',
    to: ['pip@agents.example'],
    cc: [],
    subject: 'The deck',
    text: 'You were rude to me on the call, and I will remember that.',
  },
  ...over,
});

test("a From header's name and address, or nothing when it holds no single address", () => {
  expect(fromHeader('Ada Lovelace <Ada@Example.com>')).toEqual({
    name: 'Ada Lovelace',
    address: 'ada@example.com',
  });
  expect(fromHeader('"Lovelace, Ada" <ada@example.com>')).toEqual({
    name: 'Lovelace, Ada',
    address: 'ada@example.com',
  });
  expect(fromHeader('ada@example.com')).toEqual({
    name: '',
    address: 'ada@example.com',
  });
  expect(fromHeader('a@example.com, b@example.com')).toBeUndefined();
  expect(fromHeader('')).toBeUndefined();
});

test("mail: its sender is seen under their Macro id; never the agent's own, and never what it was sent", () => {
  const own = 'pip@agents.example';
  expect(mailSaid(mail(), own, ago(0))).toMatchObject({
    id: 'mail:mail-1',
    sender_id: ada,
    from: 'Ada Lovelace',
    text: '',
  });
  expect(mailSaid(mail({ direction: 'outbound' }), own, ago(0))).toBe(
    undefined
  );
  expect(
    mailSaid(
      mail({ untrusted: { ...mail().untrusted, from: `Pip <${own}>` } }),
      own,
      ago(0)
    )
  ).toBeUndefined();
  // No person reads from a no-reply or notification address.
  for (const from of [
    'noreply@vendor.example',
    'Vendor <no-reply@vendor.example>',
    'do-not-reply@vendor.example',
    'notifications@github.example',
    'notification+abc@vendor.example',
    'MAILER-DAEMON@mail.example',
    'bounces.123@vendor.example',
  ])
    expect(
      mailSaid(mail({ untrusted: { ...mail().untrusted, from } }), own, ago(0))
    ).toBeUndefined();
  // A person whose name merely starts so is still one.
  expect(
    mailSaid(
      mail({
        untrusted: { ...mail().untrusted, from: 'notley@vendor.example' },
      }),
      own,
      ago(0)
    )?.sender_id
  ).toBe('macro|notley@vendor.example');
});

test('mail that wakes the agent makes its sender an entry and counts it, with no model: From is only a claim', async () => {
  const { people, store, asked } = counting();
  const mailbox = {
    read: async () => mail(),
    info: async () => ({ address: 'pip@agents.example', notice: undefined }),
  };
  const arrival = {
    messageId: 'mail-1',
    receivedAt: ago(0),
    injectionRisk: 'none' as const,
    traceparent: undefined,
    expected: undefined,
  };
  await seeSender(arrival, { mailbox, people, clock });
  await until(async () => (await store.load(ada)) !== undefined);
  // The display name is the sender's claim: it never names the record.
  expect(await store.load(ada)).toMatchObject({
    name: 'ada@example.com',
    seen: { count: 1 },
    events: [],
  });
  expect(asked).toEqual([]);

  // Mail screened out for injection never reached the agent.
  let read = 0;
  await seeSender(
    { ...arrival, injectionRisk: 'high' },
    {
      mailbox: {
        ...mailbox,
        read: async () => {
          read += 1;
          return mail();
        },
      },
      people,
      clock,
    }
  );
  expect(read).toBe(0);
});

test('a person an appraisal moved is reflected on at once, however little moved', async () => {
  const answers = [
    JSON.stringify({
      events: [
        { message_id: 'm', act: 'kind', importance: 1, note: 'Said thanks.' },
      ],
      details: [],
    }),
    '{"shared":"Friendly.","private":"Friendly."}',
  ];
  const asked: string[] = [];
  const { keeping, store } = kept({
    ask: async (prompt) => {
      asked.push(prompt);
      return answers[asked.length - 1] ?? '{}';
    },
  });
  await keeping.observe({
    where: 'c',
    messages: [said('m', ada, 'Thanks a lot for the quick help today.')],
  });
  expect(asked).toHaveLength(2);
  expect((await store.load(ada))?.reflection?.shared).toBe('Friendly.');
  // Nothing moved: no reflection.
  await keeping.observe({
    where: 'c',
    messages: [said('n', who.owner, 'Nothing much to say about this one.')],
  });
  expect(asked).toHaveLength(3);
});

test('a detail alone moves no feeling, so it costs no reflection', async () => {
  const { keeping, store, asked } = counting(
    JSON.stringify({
      events: [],
      details: [
        { message_id: 'm', fact: 'Lives in Lisbon', category: 'place' },
      ],
    })
  );
  await keeping.observe({
    where: 'c',
    messages: [said('m', ada, 'Please remember that I live in Lisbon now.')],
  });
  expect((await store.load(ada))?.details).toHaveLength(1);
  expect(asked).toHaveLength(1);
});
