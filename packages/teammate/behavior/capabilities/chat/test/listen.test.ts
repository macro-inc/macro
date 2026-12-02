import { expect, test } from 'bun:test';
import type { Entry, Incoming } from '../entry.ts';
import {
  inThread,
  isRelevant,
  judge,
  type Probabilities,
  screenAttributes,
} from '../listen.ts';

const me = 'macro|agent@example.com';
const owner = 'macro|owner@example.com';

const entry = (over: Partial<Entry> = {}): Entry => ({
  id: 'm1',
  root: 'm1',
  thread: null,
  dm: false,
  from: 'Ada',
  sender_id: owner,
  at: '2026-11-09T15:00:00Z',
  text: 'hello',
  ...over,
});

const incoming = (over: Partial<Entry> = {}, more: Partial<Incoming> = {}) => ({
  channelId: 'c1',
  channel: 'general',
  entry: entry(over),
  mentions: [],
  ...more,
});

const otherAgent = 'macro|agent-bob@example.com';

const never = async (): Promise<Probabilities> => {
  throw new Error('the screen must not be asked');
};

/** A screen of one question, as a new agent's `config/screen.json` has. */
const screen = {
  threshold: 0.6,
  questions: { addressed_to_me: 'Is the new message for the assistant?' },
};

const facts = (
  decide: (input: unknown) => Promise<Probabilities>,
  history: readonly Entry[] = []
) => ({
  me,
  name: 'Pip',
  history,
  screen: async () => screen,
  decide,
  failed: async () => undefined,
  isAgent: async (id: string) => id === otherAgent,
});

test('its own posts and bots are ignored', async () => {
  expect((await judge(incoming({ sender_id: me }), facts(never))).kind).toBe(
    'ignored'
  );
  expect(
    (await judge(incoming({ sender_id: 'bot|x' }), facts(never))).kind
  ).toBe('ignored');
});

test("another agent's post reaches the agent only when addressed to it", async () => {
  expect(
    await judge(
      incoming({ sender_id: otherAgent, text: 'hi all' }),
      facts(never)
    )
  ).toEqual({ kind: 'ignored', because: 'agent' });
  expect(
    await judge(incoming({ sender_id: otherAgent, dm: true }), facts(never))
  ).toMatchObject({ kind: 'relevant', by: 'dm' });
  expect(
    await judge(
      incoming({ sender_id: otherAgent }, { mentions: [me] }),
      facts(never)
    )
  ).toMatchObject({ kind: 'relevant', by: 'mention' });
});

test('a DM always reaches the agent, without the screen', async () => {
  const verdict = await judge(incoming({ dm: true }), facts(never));
  expect(verdict).toEqual({
    kind: 'relevant',
    mentioned: false,
    p: { addressed: 1 },
    by: 'dm',
  });
});

test('a mention always reaches the agent: recorded, or only in the text', async () => {
  const recorded = await judge(incoming({}, { mentions: [me] }), facts(never));
  expect(recorded).toMatchObject({
    kind: 'relevant',
    mentioned: true,
    by: 'mention',
  });
  const tagged = await judge(
    incoming({
      text: `<m-user-mention>{"userId":"${me}","email":"agent@example.com"}</m-user-mention> hi`,
    }),
    facts(never)
  );
  expect(tagged).toMatchObject({ kind: 'relevant', mentioned: true });
});

test('a screen the agent broke never costs a DM, and other messages fall back to the thread', async () => {
  const failures: unknown[] = [];
  const broken = {
    ...facts(never),
    screen: async () => {
      throw new Error('threshold: too big');
    },
    failed: async (error: unknown) => {
      failures.push(error);
    },
  };
  expect(await judge(incoming({ dm: true }), broken)).toMatchObject({
    kind: 'relevant',
    by: 'dm',
  });
  expect(failures).toEqual([]);
  expect(await judge(incoming({ text: 'hi all' }), broken)).toMatchObject({
    kind: 'irrelevant',
    by: 'screen_failed',
  });
  expect(String(failures[0])).toContain('threshold: too big');
});

test('a mention of someone else goes to the screen', async () => {
  const verdict = await judge(
    incoming({
      text: '<m-user-mention>{"userId":"macro|bo@example.com"}</m-user-mention> hi',
    }),
    facts(async () => ({ addressed_to_me: 0.1 }))
  );
  expect(verdict.kind).toBe('irrelevant');
});

test("the screen is told the agent's configured name and id", async () => {
  const asked: unknown[] = [];
  await judge(
    incoming({ text: 'Pip, can you look at this?' }),
    facts(async (input) => {
      asked.push(input);
      return { addressed_to_me: 0.9 };
    })
  );
  expect(asked[0]).toMatchObject({ assistant: { name: 'Pip', id: me } });
});

test("any of the screen's questions clearing the bar is enough; other keys count for nothing", () => {
  const two = {
    threshold: 0.6,
    questions: { addressed_to_me: '?', about_my_work: '?' },
  };
  expect(isRelevant({ addressed_to_me: 0.6 }, two)).toBe(true);
  expect(isRelevant({ about_my_work: 0.7 }, two)).toBe(true);
  expect(isRelevant({ addressed_to_me: 0.5, about_my_work: 0.5 }, two)).toBe(
    false
  );
  expect(isRelevant({ fallback: 1, something_else: 1 }, two)).toBe(false);
});

test('a failing screen is asked again with less history', async () => {
  const asked: unknown[] = [];
  const history = [1, 2, 3, 4].map((n) => entry({ id: `h${n}` }));
  const verdict = await judge(
    incoming(),
    facts(async (input) => {
      asked.push(input);
      if (asked.length === 1) throw new Error('400');
      return { addressed_to_me: 0.9 };
    }, history)
  );
  expect(verdict.kind).toBe('relevant');
  expect(asked).toHaveLength(2);
  expect(asked[1]).toMatchObject({
    recent_messages: [{ id: 'h3' }, { id: 'h4' }],
  });
});

test('when the screen keeps failing, a reply in a thread the agent is in is for it', async () => {
  const failing = async (): Promise<Probabilities> => {
    throw new Error('400');
  };
  const history = [entry({ id: 't1', sender_id: me, thread: 'root1' })];
  const inside = await judge(
    incoming({ thread: 'root1' }),
    facts(failing, history)
  );
  expect(inside).toMatchObject({
    kind: 'relevant',
    p: { fallback: 1 },
    by: 'screen_failed',
  });
  const outside = await judge(
    incoming({ thread: 'other' }),
    facts(failing, history)
  );
  expect(outside.kind).toBe('irrelevant');
  expect(inThread(history, me, null)).toBe(false);
});

test('the screen span records the verdict and each probability by question, never the message', () => {
  expect(
    screenAttributes({
      kind: 'relevant',
      mentioned: false,
      p: { asks_agent: 0.92, about_agent: 0.1 },
      by: 'screen',
    })
  ).toEqual({
    'chat.screen.verdict': 'relevant',
    'chat.screen.reason': 'screen',
    'chat.screen.mentioned': false,
    'chat.screen.p.asks_agent': 0.92,
    'chat.screen.p.about_agent': 0.1,
  });
  expect(
    screenAttributes({
      kind: 'irrelevant',
      p: { fallback: 1 },
      by: 'screen_failed',
    })
  ).toEqual({
    'chat.screen.verdict': 'irrelevant',
    'chat.screen.reason': 'screen_failed',
    'chat.screen.p.fallback': 1,
  });
  expect(screenAttributes({ kind: 'ignored', because: 'bot' })).toEqual({
    'chat.screen.verdict': 'ignored',
    'chat.screen.reason': 'bot',
  });
  // The reason is what judge decided, whatever the screen's keys are called.
  expect(
    screenAttributes({
      kind: 'irrelevant',
      p: { addressed: 0.9, fallback: 0.1 },
      by: 'screen',
    })['chat.screen.reason']
  ).toBe('screen');
});

test('the screen span records at most eight well-formed question keys', () => {
  const p = Object.fromEntries([
    ['Bad Key', 0.5],
    ...Array.from({ length: 12 }, (_, i) => [`q${i}`, i / 100]),
  ]);
  const attributes = screenAttributes({ kind: 'irrelevant', p, by: 'screen' });
  const keys = Object.keys(attributes).filter((key) =>
    key.startsWith('chat.screen.p.')
  );
  expect(keys).toHaveLength(8);
  expect(keys).not.toContain('chat.screen.p.Bad Key');
});
