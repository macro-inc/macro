import { expect, test } from 'bun:test';
import { applyProposal } from '../appraise.ts';
import { appraiseCall } from '../index.ts';
import { forgotten } from '../memory.ts';
import { acts, feel, stance } from '../rules.ts';
import { memoryStore, Person } from '../store.ts';
import {
  maxInteractions,
  maxRows,
  personKey,
  row,
  rows,
  seriesDays,
  view,
} from '../view.ts';
import { ada, ago, clock, event, kept, now, said, who } from './fakes.ts';

const bo = 'macro|bo@example.com';

const person = (extra: Partial<Person> = {}): Person => ({
  id: ada,
  name: 'Ada',
  events: [],
  details: [],
  ...extra,
});

test("a person's key is the first 16 hex of their id's sha256, the same on every read", () => {
  expect(personKey(ada)).toMatch(/^[0-9a-f]{16}$/);
  expect(personKey(ada)).toBe(personKey(ada));
  expect(personKey(ada)).not.toBe(personKey(bo));
  expect(personKey('')).toBe('e3b0c44298fc1c14');
});

test('a row has the feeling and stance the rules give, and last contact from seen', () => {
  const events = [event('helped', 3, 2), event('kept_word', 2, 10)];
  const shown = row(
    person({
      events,
      seen: { first: ago(40), last: ago(1), count: 7 },
    }),
    now
  );
  expect(shown.feeling).toEqual(feel(events, now));
  expect(shown.stance).toBe(stance(feel(events, now)));
  expect(shown).toMatchObject({
    key: personKey(ada),
    userId: ada,
    name: 'Ada',
    known: true,
    lastContact: ago(1),
    forgotten: false,
  });
});

test('without seen, last contact is the newest event, and someone never met has none', () => {
  expect(
    row(person({ events: [event('kind', 2, 9), event('helped', 2, 3)] }), now)
      .lastContact
  ).toBe(ago(3));
  const met = row(person(), now);
  expect(met).toMatchObject({
    lastContact: null,
    known: false,
    stance: 'neutral',
  });
  expect(met.feeling).toEqual({ like: 0, trust: 0, respect: 0 });
});

test('a card has seen, newest-first interactions with what each act moves, and opaque ids', () => {
  const shown = view(
    person({
      seen: { first: ago(60), last: ago(1), count: 12 },
      events: [
        event('good_work', 2, 20, { source: 'message-1', channel: 'chat' }),
        event('broke_word', 3, 5, { source: 'message-2', channel: 'call' }),
        event('helped', 1, 2, { source: 'message-3' }),
      ],
    }),
    now
  );
  expect(shown).toMatchObject({
    firstMet: ago(60),
    interactionCount: 12,
    byChannel: null,
    forgottenAt: null,
  });
  expect(shown.interactions.map(({ act }) => act)).toEqual([
    'helped',
    'broke_word',
    'good_work',
  ]);
  const [helped, broke] = shown.interactions;
  expect(helped).toMatchObject({
    channel: null,
    summary: 'helped note',
    importance: 1,
    private: false,
    moved: {
      like: acts.helped.like,
      trust: acts.helped.trust,
      respect: acts.helped.respect,
    },
  });
  expect(broke?.channel).toBe('call');
  for (const { id } of shown.interactions) {
    expect(id).toMatch(/^[0-9a-f]{16}$/);
    expect(JSON.stringify(shown)).not.toContain('message-');
  }
  expect(new Set(shown.interactions.map(({ id }) => id)).size).toBe(3);
});

test('the series is one point a day for 90 days, each the feeling from the events made by then', () => {
  const events = [event('helped', 3, 60), event('false_claim', 2, 10)];
  const { series } = view(person({ events }), now);
  expect(series).toHaveLength(seriesDays + 1);
  expect(series.at(-1)).toEqual({ at: now.toString(), ...feel(events, now) });
  const first = series[0];
  expect(first).toMatchObject({ like: 0, trust: 0, respect: 0 });
  const before = Temporal.Instant.from(ago(30));
  const point = series.find(({ at }) => at === before.toString());
  const sofar = events.filter(
    ({ at }) => Temporal.Instant.compare(Temporal.Instant.from(at), before) <= 0
  );
  expect(point).toEqual({ at: before.toString(), ...feel(sofar, before) });
  // Before the lie, only the help counted.
  expect(point?.trust).toBeGreaterThan(series.at(-1)?.trust ?? 0);
});

test('a private event shows its date, act and importance, never its note', () => {
  const shown = view(
    person({ events: [event('kept_word', 2, 1, { private: true })] }),
    now
  );
  expect(shown.interactions[0]).toMatchObject({
    at: ago(1),
    act: 'kept_word',
    importance: 2,
    private: true,
    summary: '',
  });
  expect(JSON.stringify(shown)).not.toContain('kept_word note');
});

test('the owner gets the shared reflection, never the private one, and none written from another stance', () => {
  const events = [event('helped', 3, 1)];
  const warm = stance(feel(events, now));
  const reflection = {
    at: ago(1),
    shared: 'Reliable and generous.',
    private: 'Told me about the move.',
    stance: warm,
  };
  const shown = view(person({ events, reflection }), now);
  expect(shown.reflection).toEqual({
    at: ago(1),
    text: 'Reliable and generous.',
  });
  expect(JSON.stringify(shown)).not.toContain('the move');
  expect(
    view(person({ events, reflection: { ...reflection, stance: 'cold' } }), now)
      .reflection
  ).toBeNull();
  expect(
    view(person({ events, reflection: { ...reflection, shared: '' } }), now)
      .reflection
  ).toBeNull();
});

test('someone forgotten shows only dates: no notes, no details, no reflection', async () => {
  const records = memoryStore({ clock });
  await records.update(ada, 'Ada', (current) => ({
    ...current,
    seen: { first: ago(30), last: ago(2), count: 4 },
    events: [event('false_claim', 3, 2)],
    details: [
      { at: ago(2), fact: 'Lives in Oslo.', private: false, source: 'x' },
    ],
    reflection: {
      at: ago(1),
      shared: 'Not to be trusted.',
      private: 'x',
      stance: 'cold',
    },
  }));
  await records.update(ada, '', (current) => forgotten(current, ago(0)));
  const stored = await records.load(ada);
  if (stored === undefined) throw new Error('no record');
  const shown = view(stored, now);
  expect(shown).toMatchObject({
    forgotten: true,
    forgottenAt: ago(0),
    firstMet: ago(30),
    lastContact: ago(2),
    reflection: null,
    known: false,
  });
  expect(shown.interactions[0]).toMatchObject({ at: ago(2), summary: '' });
  expect(JSON.stringify(shown)).not.toMatch(/Oslo|trusted|false_claim note/);
  // The impression still counts.
  expect(shown.feeling.trust).toBeLessThan(0);
  // Forgotten before forgottenAt was kept: the events say so.
  expect(
    row(person({ events: [event('kind', 2, 1, { forgotten: true })] }), now)
      .forgotten
  ).toBe(true);
});

test('someone forgotten who did something notable since is no longer shown as forgotten', () => {
  const forgottenTwoDaysAgo = forgotten(
    person({ events: [event('kind', 2, 5)] }),
    ago(2)
  );
  expect(row(forgottenTwoDaysAgo, now).forgotten).toBe(true);
  const since = {
    ...forgottenTwoDaysAgo,
    events: [...forgottenTwoDaysAgo.events, event('helped', 2, 1)],
  };
  expect(row(since, now)).toMatchObject({ forgotten: false, known: true });
  // When they were forgotten still shows.
  expect(view(since, now).forgottenAt).toBe(ago(2));
  // Forgotten with nothing to forget, and nothing since.
  expect(row(person({ forgottenAt: ago(2) }), now).forgotten).toBe(true);
});

test('forgotten events of the same act and instant keep apart ids', () => {
  const twice = forgotten(
    person({
      events: [
        event('kind', 2, 3, { source: 'message-1' }),
        event('kind', 2, 3, { source: 'message-2' }),
      ],
    }),
    ago(1)
  );
  const ids = view(twice, now).interactions.map(({ id }) => id);
  expect(new Set(ids).size).toBe(2);
});

test('an interaction count past what Macro reads shows as the most it reads', () => {
  expect(
    view(person({ seen: { first: ago(2), last: ago(1), count: 2 ** 40 } }), now)
      .interactionCount
  ).toBe(2 ** 32 - 1);
});

test('a list holds at most 500 people, the most recently seen first; a card at most 120 interactions', () => {
  const many = Array.from({ length: maxRows + 20 }, (_, index) =>
    person({
      id: `macro|p${index}@example.com`,
      name: `P${index}`,
      seen: { first: ago(400), last: ago(index % 300), count: 1 },
    })
  );
  const listed = rows(many, now);
  expect(listed).toHaveLength(maxRows);
  expect(listed[0]?.lastContact).toBe(ago(0));
  const dates = listed.map(({ lastContact }) => Date.parse(lastContact ?? ''));
  expect(dates).toEqual(dates.toSorted((a, b) => b - a));
  const busy = person({
    events: Array.from({ length: maxInteractions + 30 }, (_, index) =>
      event('helped', 1, index + 1)
    ),
  });
  const shown = view(busy, now);
  expect(shown.interactions).toHaveLength(maxInteractions);
  expect(shown.interactions[0]?.at).toBe(ago(1));
});

test('a name or note too long for an answer is cut', () => {
  const shown = view(
    person({
      name: 'A'.repeat(5000),
      events: [event('kind', 2, 1, { note: 'n'.repeat(5000) })],
    }),
    now
  );
  expect(shown.name.length).toBeLessThanOrEqual(200);
  expect(shown.interactions[0]?.summary.length).toBeLessThanOrEqual(500);
});

test('records from before seen, channel and forgottenAt still parse and show', () => {
  const old = Person.parse({
    id: ada,
    name: 'Ada',
    events: [
      {
        at: ago(3),
        act: 'helped',
        importance: 2,
        note: 'fixed the build',
        private: false,
        source: 'm',
      },
    ],
    details: [],
  });
  const shown = view(old, now);
  expect(shown).toMatchObject({
    firstMet: null,
    interactionCount: null,
    forgottenAt: null,
    forgotten: false,
    lastContact: ago(3),
  });
  expect(shown.interactions[0]).toMatchObject({
    channel: null,
    summary: 'fixed the build',
  });
});

test('an appraised chat event is recorded as chat, whatever channel id its entry carries', async () => {
  const records = memoryStore({ clock });
  // A chat entry's `channel` is its channel's id, not where it was said.
  const entry = { ...said('m1'), channel: 'channel-1' };
  await applyProposal(
    {
      events: [{ message_id: 'm1', act: 'helped', importance: 2, note: 'x' }],
      details: [],
    },
    [entry],
    { store: records, who, now }
  );
  const [recorded] = (await records.load(ada))?.events ?? [];
  expect(recorded?.channel).toBe('chat');
});

test("an appraised call's event is recorded as the call's", async () => {
  const { keeping, store } = kept({
    ask: async () =>
      JSON.stringify({
        events: [
          {
            message_id: 'call-1:1',
            act: 'kept_word',
            importance: 2,
            note: 'x',
          },
        ],
        details: [],
      }),
  });
  await appraiseCall(
    { keeping, clock },
    {
      callId: 'call-1',
      events: [
        {
          t: 1,
          type: 'turn.heard',
          who: ada,
          text: 'I sent the figures as promised',
        },
      ],
    }
  );
  expect((await store.load(ada))?.events[0]?.channel).toBe('call');
});

test('every instant goes out as RFC 3339 in UTC, and a count that is no whole number as none', () => {
  const rfc3339 = /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?Z$/;
  const odd = person({
    events: [event('helped', 2, 1, { at: '2026-11-04T10:00:00Z[UTC]' })],
    seen: {
      first: '2026-10-01T09:00+00:00',
      last: '2026-11-04T10:00:00Z[UTC]',
      count: 2.5,
    },
    forgottenAt: '2026-11-04T11:00:00+01:00',
    reflection: {
      at: '2026-11-04T12:00Z',
      shared: 'Reliable.',
      private: '',
      stance: stance(feel([event('helped', 2, 1)], now)),
    },
  });
  // The record is one the store accepts as it is.
  expect(Person.safeParse(odd).success).toBe(true);

  const shown = view(odd, now);
  for (const at of [
    shown.lastContact,
    shown.firstMet,
    shown.forgottenAt,
    shown.reflection?.at,
    ...shown.interactions.map(({ at }) => at),
  ])
    expect(at).toMatch(rfc3339);
  expect(shown.lastContact).toBe('2026-11-04T10:00:00Z');
  expect(shown.firstMet).toBe('2026-10-01T09:00:00Z');
  expect(shown.forgottenAt).toBe('2026-11-04T10:00:00Z');
  expect(shown.interactionCount).toBeNull();
  expect(
    view(person({ seen: { first: ago(2), last: ago(1), count: -1 } }), now)
      .interactionCount
  ).toBeNull();
  expect(
    view(person({ seen: { first: ago(2), last: ago(1), count: 4 } }), now)
      .interactionCount
  ).toBe(4);
  expect(row(odd, now).lastContact).toBe('2026-11-04T10:00:00Z');
});
