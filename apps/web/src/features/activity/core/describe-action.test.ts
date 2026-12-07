import { describe, expect, it } from 'vitest';
import {
  describeAction,
  describeActionForEntity,
  describeRun,
} from './describe-action';
import type { ActivityAction, ActivityEvent } from './event';

const DESCRIBE_CASES: Array<[ActivityAction, string]> = [
  [{ kind: 'created' }, 'created this'],
  [{ kind: 'edited' }, 'made an edit'],
  [{ kind: 'opened' }, 'opened this'],
  [{ kind: 'deleted' }, 'deleted this'],
  [{ kind: 'messaged' }, 'sent a message'],
  [{ kind: 'email-sent' }, 'sent an email'],
  [
    { kind: 'property-changed', property: 'prop-1', from: null, to: 'Done' },
    'changed a property',
  ],
  [
    { kind: 'participant-added', participant: 'macro|sarah@example.com' },
    'added a participant',
  ],
  [
    { kind: 'participant-removed', participant: 'macro|sarah@example.com' },
    'removed a participant',
  ],
  [{ kind: 'call-started' }, 'started a call'],
  [{ kind: 'responded' }, 'responded'],
  [
    {
      kind: 'time-logged',
      minutes: 90,
      entryDate: '2026-11-20',
      source: 'manual',
    },
    'logged 1h 30m',
  ],
];

const ENTITY_CASES: Array<
  [ActivityAction, { verb: string; connector?: string }]
> = [
  [{ kind: 'created' }, { verb: 'created' }],
  [
    { kind: 'task-added', taskId: 'task' },
    { verb: 'added a task', connector: 'to' },
  ],
  [
    { kind: 'task-removed', taskId: 'task' },
    { verb: 'removed a task', connector: 'from' },
  ],
  [{ kind: 'messaged' }, { verb: 'sent a message', connector: 'in' }],
  [{ kind: 'responded' }, { verb: 'responded', connector: 'to' }],
  [
    {
      kind: 'time-logged',
      minutes: 90,
      entryDate: '2026-11-20',
      source: 'manual',
    },
    { verb: 'logged 1h 30m', connector: 'on' },
  ],
  [
    { kind: 'participant-added', participant: 'macro|sarah@example.com' },
    { verb: 'added a participant', connector: 'to' },
  ],
  [
    { kind: 'property-changed', property: 'prop-1', from: null, to: 'Done' },
    { verb: 'changed a property', connector: 'on' },
  ],
];

describe('describeAction', () => {
  it.each(DESCRIBE_CASES)('describes %j', (action, expected) => {
    expect(describeAction(action)).toBe(expected);
  });

  it.each(ENTITY_CASES)(
    'pairs %j with its entity connector',
    (action, expected) => {
      expect(describeActionForEntity(action)).toEqual(expected);
    }
  );

  it('humanizes the raw tag of an unknown action instead of hiding it', () => {
    expect(
      describeAction({
        kind: 'unknown',
        tag: 'transmogrified_thoroughly',
      })
    ).toBe('transmogrified thoroughly');
  });

  const COUNTED_CASES: Array<[ActivityAction, string]> = [
    [{ kind: 'created' }, 'created this 5 times'],
    [{ kind: 'edited' }, 'made 5 edits'],
    [{ kind: 'opened' }, 'opened this 5 times'],
    [{ kind: 'deleted' }, 'deleted this 5 times'],
    [{ kind: 'messaged' }, 'sent 5 messages'],
    [{ kind: 'email-sent' }, 'sent 5 emails'],
    [
      { kind: 'property-changed', property: 'prop-1', from: null, to: 'Done' },
      'made 5 property changes',
    ],
    [
      { kind: 'participant-added', participant: 'macro|sarah@example.com' },
      'added 5 participants',
    ],
    [
      { kind: 'participant-removed', participant: 'macro|sarah@example.com' },
      'removed 5 participants',
    ],
    [{ kind: 'call-started' }, 'started 5 calls'],
    [{ kind: 'unknown', tag: 'transmogrified' }, 'transmogrified 5 times'],
    [
      {
        kind: 'time-logged',
        minutes: 90,
        entryDate: '2026-11-20',
        source: 'manual',
      },
      'logged 1h 30m in 5 entries',
    ],
  ];

  it.each(COUNTED_CASES)('folds a run count into %j', (action, expected) => {
    expect(describeAction(action, 5)).toBe(expected);
  });

  it('reads a count of one as the plain phrase', () => {
    expect(describeAction({ kind: 'edited' }, 1)).toBe('made an edit');
  });
});

describe('describeRun', () => {
  const event = (id: string, action: ActivityAction): ActivityEvent => ({
    id,
    actorId: 'macro|sarah@example.com',
    entityId: 'doc-1',
    entityType: 'document',
    occurredAt: '2026-08-21T12:00:00.000Z',
    action,
  });

  it('carries no count for a single', () => {
    expect(
      describeRun({ kind: 'single', event: event('a', { kind: 'edited' }) })
    ).toEqual({
      action: { kind: 'edited' },
      countLabel: undefined,
      countShort: undefined,
    });
  });

  it('counts a run in times', () => {
    const events = ['a', 'b', 'c', 'd', 'e'].map((id) =>
      event(id, { kind: 'edited' })
    );
    expect(
      describeRun({
        kind: 'run',
        events,
        first: events[0],
        last: events[events.length - 1],
      })
    ).toEqual({
      action: { kind: 'edited' },
      countLabel: '5 times',
      countShort: '×5',
    });
  });

  it('counts a property run in changes and reads the net change', () => {
    const newest = event('b', {
      kind: 'property-changed',
      property: 'status',
      from: 'B',
      to: 'C',
    });
    const oldest = event('a', {
      kind: 'property-changed',
      property: 'status',
      from: 'A',
      to: 'B',
    });
    expect(
      describeRun({
        kind: 'run',
        events: [newest, oldest],
        first: newest,
        last: oldest,
      })
    ).toEqual({
      action: {
        kind: 'property-changed',
        property: 'status',
        from: 'A',
        to: 'C',
      },
      countLabel: '2 changes',
      countShort: '×2',
    });
  });

  it('counts a run of logged time in entries and reads its total', () => {
    const newest = event('b', {
      kind: 'time-logged',
      minutes: 30,
      entryDate: '2026-11-21',
      source: 'timer',
    });
    const oldest = event('a', {
      kind: 'time-logged',
      minutes: 45,
      entryDate: '2026-11-20',
      source: 'manual',
    });
    expect(
      describeRun({
        kind: 'run',
        events: [newest, oldest],
        first: newest,
        last: oldest,
      })
    ).toEqual({
      action: {
        kind: 'time-logged',
        minutes: 75,
        entryDate: '2026-11-21',
        source: 'timer',
      },
      countLabel: '2 entries',
      countShort: '×2',
    });
  });
});

describe('merge phrases', () => {
  const merge = (names: (string | null)[]): ActivityAction => ({
    kind: 'record-merged',
    merged: names.map((name, index) => ({ id: `c${index}`, name })),
    dropped: [],
  });

  it('names what was merged into the entity', () => {
    expect(describeAction(merge(['Old Co']))).toBe('merged Old Co into this');
    expect(describeAction(merge(['Old Co', null]))).toBe(
      'merged Old Co and a company into this'
    );
    expect(describeAction(merge(['A', 'B', 'C', 'D']))).toBe(
      'merged A, B and 2 more into this'
    );
    expect(describeActionForEntity(merge(['Old Co']))).toEqual({
      verb: 'merged Old Co',
      connector: 'into',
    });
  });
});
