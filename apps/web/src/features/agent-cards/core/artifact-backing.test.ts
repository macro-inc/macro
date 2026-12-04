import type { RoutineTask } from '@service-scheduled-action/generated/schemas';
import { describe, expect, it } from 'vitest';
import {
  type ArtifactBacking,
  type Resolved,
  routineServes,
  visibleCards,
} from './artifact-backing';
import type { CardItem } from './types';

const known = <T>(value: T): Resolved<T> => ({ kind: 'known', value });
const PENDING = { kind: 'pending' } as const;

const ARTIFACT: ArtifactBacking = {
  documentId: 'artifact-1',
  databaseId: 'db-1',
  routineIds: ['refresh-routine'],
};

const codeRoutine = (source: string, knobId?: string): RoutineTask => ({
  steps: [
    {
      type: 'code',
      title: 'Sync',
      source,
      knobs: knobId
        ? [
            {
              type: 'entity',
              name: 'rows',
              label: 'Rows',
              entity_types: ['database'],
              value: { id: knobId, type: 'database' },
            },
          ]
        : [],
    },
  ],
});

const ids = (cards: CardItem[]) => cards.map((card) => card.id);

describe('the cards a widget draws', () => {
  const items: CardItem[] = [
    { type: 'document', id: 'artifact-1' },
    { type: 'database', id: 'db-1' },
    { type: 'routine', id: 'refresh-routine' },
    { type: 'routine', id: 'feeding-routine' },
  ];

  it('keeps only the artifact when its database and routines are shown too', () => {
    const cards = visibleCards(
      items,
      new Map([['artifact-1', known(ARTIFACT)]]),
      new Map([
        [
          'refresh-routine',
          known(codeRoutine('export async function main() {}')),
        ],
        [
          'feeding-routine',
          known(
            codeRoutine(
              "export async function main({ macro }) { macro.databases.byId('db-1') }"
            )
          ),
        ],
      ])
    );
    expect(ids(cards)).toEqual(['artifact-1']);
  });

  it('holds database and routine cards back until the documents are known', () => {
    const cards = visibleCards(
      items,
      new Map([['artifact-1', PENDING]]),
      new Map()
    );
    expect(ids(cards)).toEqual(['artifact-1']);
  });

  it('holds a routine back while it loads, when an artifact could own it', () => {
    const cards = visibleCards(
      [
        { type: 'document', id: 'artifact-1' },
        { type: 'routine', id: 'other' },
      ],
      new Map([['artifact-1', known(ARTIFACT)]]),
      new Map([['other', PENDING]])
    );
    expect(ids(cards)).toEqual(['artifact-1']);
  });

  it('keeps every card beside a document that is not an artifact', () => {
    const cards = visibleCards(
      items,
      new Map([['artifact-1', known(undefined)]]),
      new Map()
    );
    expect(ids(cards)).toEqual(ids(items));
  });

  it('keeps a database and routine the artifact does not stand for', () => {
    const cards = visibleCards(
      [
        { type: 'document', id: 'artifact-1' },
        { type: 'database', id: 'db-other' },
        { type: 'routine', id: 'unrelated' },
      ],
      new Map([['artifact-1', known(ARTIFACT)]]),
      new Map([['unrelated', known(codeRoutine('return 1'))]])
    );
    expect(ids(cards)).toEqual(['artifact-1', 'db-other', 'unrelated']);
  });

  it('shows a database and routine at once when no document is presented', () => {
    const cards = visibleCards(
      [
        { type: 'database', id: 'db-1' },
        { type: 'routine', id: 'refresh-routine' },
      ],
      new Map(),
      new Map()
    );
    expect(ids(cards)).toEqual(['db-1', 'refresh-routine']);
  });
});

describe('whether a routine serves an artifact', () => {
  it('reads an entity knob holding its database', () => {
    expect(routineServes(codeRoutine('return 1', 'db-1'), ['db-1'])).toBe(true);
  });

  it('reads code that names the artifact', () => {
    expect(
      routineServes(
        codeRoutine("macro.artifacts.byId('artifact-1').database()"),
        ['artifact-1', 'db-1']
      )
    ).toBe(true);
  });

  it('reads an agent step and a single agent task', () => {
    expect(
      routineServes(
        { steps: [{ type: 'agent', instructions: 'Summarize into db-1' }] },
        ['db-1']
      )
    ).toBe(true);
    expect(
      routineServes({ prompt: '', user_prompt: 'Write rows into db-1' }, [
        'db-1',
      ])
    ).toBe(true);
  });

  it('finds nothing in a routine that names neither', () => {
    expect(routineServes(codeRoutine('return 1', 'db-2'), ['db-1'])).toBe(
      false
    );
  });
});
