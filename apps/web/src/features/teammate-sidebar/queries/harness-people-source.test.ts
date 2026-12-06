import type {
  PeopleAnswer,
  PersonAnswer,
  PersonView,
  UnavailableReason,
} from '@service-agent-harness/generated/schemas';
import { err, ok } from 'neverthrow';
import { describe, expect, it } from 'vitest';
import {
  createHarnessPeopleSource,
  type HarnessPeopleClient,
} from './harness-people-source';

const AGENT = 'macro|atlas-agent@example.test';

const PERSON: PersonView = {
  key: 'd47e361c094cd4cf',
  userId: 'macro|fake.two@example.com',
  name: 'Invented Person Two',
  feeling: { like: -2, trust: -15, respect: -5 },
  stance: 'neutral',
  known: true,
  lastContact: '2026-12-04T10:00:00Z',
  forgotten: false,
  firstMet: '2026-11-30T08:00:00Z',
  interactionCount: null,
  byChannel: null,
  forgottenAt: null,
  reflection: null,
  interactions: [
    {
      id: 'e1',
      at: '2026-12-04T10:00:00Z',
      channel: 'call',
      summary: 'Invented: missed the agreed call.',
      act: 'broke_word',
      importance: 2,
      private: false,
      moved: { like: -3, trust: -18, respect: -6 },
    },
    {
      id: 'e2',
      at: '2026-12-02T10:00:00Z',
      // Recorded before channels were.
      channel: null,
      // Private: the owner never gets the note.
      summary: '',
      act: 'shared_credit',
      importance: 1,
      private: true,
      moved: { like: 4, trust: 2, respect: 4 },
    },
  ],
  series: [{ at: '2026-12-04T10:00:00Z', like: -2, trust: -15, respect: -5 }],
};

/** A harness client that answers each read with what the test gives it. */
function fakeClient(answers: {
  list?: PeopleAnswer;
  card?: PersonAnswer;
  failed?: 'NOT_FOUND' | 'SERVER_ERROR';
}): HarnessPeopleClient {
  const failed = [
    { code: answers.failed ?? 'SERVER_ERROR', message: 'refused' },
  ];
  return {
    list: async () =>
      answers.failed || !answers.list ? err(failed) : ok(answers.list),
    card: async (_agent, key) => {
      if (answers.failed || !answers.card) return err(failed);
      if (answers.card.state === 'ready' && answers.card.person?.key !== key)
        return ok({ ...answers.card, person: null });
      return ok(answers.card);
    },
  };
}

describe('teammate people: the harness source', () => {
  it('lists people by their opaque key, with a status from the feeling', async () => {
    const source = createHarnessPeopleSource(
      fakeClient({
        list: {
          state: 'ready',
          asOf: '2026-12-04T10:00:00.000Z',
          people: [PERSON],
          unreadable: 1,
        },
      }),
      AGENT
    );
    const read = (await source.list())._unsafeUnwrap();
    expect(read).toEqual({
      state: 'ready',
      value: [
        {
          id: 'd47e361c094cd4cf',
          name: 'Invented Person Two',
          handle: 'fake.two@example.com',
          feeling: { like: -2, trust: -15, respect: -5 },
          known: true,
          status: 'neutral',
          lastContact: '2026-12-04T10:00:00Z',
          forgotten: false,
        },
      ],
    });
  });

  it('keeps an unknown act, a missing channel and a private event without its note', async () => {
    const source = createHarnessPeopleSource(
      fakeClient({
        card: {
          state: 'ready',
          asOf: '2026-12-04T10:00:00.000Z',
          person: PERSON,
        },
      }),
      AGENT
    );
    const read = (await source.card(PERSON.key))._unsafeUnwrap();
    const card = read.state === 'ready' ? read.value : null;
    expect(card).toMatchObject({ id: PERSON.key, known: true });
    expect(card?.interactionCount).toBeUndefined();
    expect(card?.reflection).toBeUndefined();
    expect(card?.interactions).toEqual([
      {
        id: 'e1',
        at: '2026-12-04T10:00:00Z',
        channel: 'call',
        summary: 'Invented: missed the agreed call.',
        act: 'broke_word',
        moved: { like: -3, trust: -18, respect: -6 },
        private: false,
      },
      {
        id: 'e2',
        at: '2026-12-02T10:00:00Z',
        channel: undefined,
        summary: '',
        act: 'other',
        moved: { like: 4, trust: 2, respect: 4 },
        private: true,
      },
    ]);
  });

  it('reads a person the teammate has no record of as null', async () => {
    const source = createHarnessPeopleSource(
      fakeClient({
        card: {
          state: 'ready',
          asOf: '2026-12-04T10:00:00.000Z',
          person: PERSON,
        },
      }),
      AGENT
    );
    expect((await source.card('someone-else'))._unsafeUnwrap()).toEqual({
      state: 'ready',
      value: null,
    });
  });

  it('tells an asleep computer from an outdated one and one that can’t answer', async () => {
    const readOf = async (list: PeopleAnswer) =>
      (
        await createHarnessPeopleSource(fakeClient({ list }), AGENT).list()
      )._unsafeUnwrap();
    expect(await readOf({ state: 'asleep' })).toEqual({ state: 'asleep' });
    expect(await readOf({ state: 'unavailable', reason: 'outdated' })).toEqual({
      state: 'outdated',
    });
    for (const reason of ['noComputer', 'agentStopped'] as const)
      expect(await readOf({ state: 'unavailable', reason })).toEqual({
        state: 'notYet',
      });
    // `new` stands for a reason a newer harness sends that this build doesn't know.
    for (const reason of ['unreachable', 'new'] as UnavailableReason[])
      expect(await readOf({ state: 'unavailable', reason })).toEqual({
        state: 'unavailable',
      });
  });

  it('reads a 404 (the read not served yet) as not yet, and another failure as an error', async () => {
    const readWith = (failed: 'NOT_FOUND' | 'SERVER_ERROR') =>
      createHarnessPeopleSource(fakeClient({ failed }), AGENT).list();
    expect((await readWith('NOT_FOUND'))._unsafeUnwrap()).toEqual({
      state: 'notYet',
    });
    expect((await readWith('SERVER_ERROR'))._unsafeUnwrapErr()[0]?.code).toBe(
      'SERVER_ERROR'
    );
  });
});
