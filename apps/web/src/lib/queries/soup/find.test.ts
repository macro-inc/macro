import type { EntityData } from '@entity';
import type {
  GraphqlEntityFilterAst,
  SoupInitialInput,
} from '@service-storage/graphql/generated/graphql';
import { describe, expect, it } from 'vitest';
import {
  type EntityFilterCacheResult,
  parseCacheRevision,
} from '../../graphql-cache/protocol';
import {
  readSoupFindMatches,
  type SoupFindPorts,
  soupFindFilters,
} from './find';
import { groupedDocument } from './graphql/grouped-test-fixtures';

const REVISION = parseCacheRevision('1');
const NIL = '00000000-0000-0000-0000-000000000000';
const OWNER = 'macro|owner@example.com';

/** A list of the viewer's documents and chats, all else excluded. */
const LIST_FILTERS: GraphqlEntityFilterAst = {
  documentFilter: { literal: { owner: OWNER } },
  chatFilter: { literal: { owner: OWNER } },
  projectFilter: { literal: { projectIdSelf: NIL } },
  emailFilter: { tree: { literal: { threadId: NIL } } },
  channelFilter: { literal: { channelId: NIL } },
  channelThreadFilter: { literal: { threadId: NIL } },
  callFilter: { literal: { callId: NIL } },
  crmCompanyFilter: { literal: { id: NIL } },
  calendarEventFilter: { literal: { id: NIL } },
  foreignEntityFilter: { literal: { id: NIL } },
};

const LIST_INPUT: SoupInitialInput = {
  filters: LIST_FILTERS,
  sortMethod: 'UPDATED_AT',
  sortDirection: 'DESC',
  limit: 20,
};

/** The titles of the documents the fake reads return, by id. */
const TITLES: Record<string, string> = {
  d1: 'Launch plan',
  d2: 'Budget',
  d3: 'Plan B',
  d9: 'Plan C',
  t1: 'Plan sprint',
  t2: 'Plan demo',
  t3: 'Plan retro',
};

/** Maps a record to the row a list renders, by the titles above. */
const entityOf: SoupFindPorts['entityOf'] = (record) => ({
  type: 'document',
  id: record.id,
  name: TITLES[record.id] ?? '',
  ownerId: OWNER,
});

const titleContains = (term: string) => (entity: EntityData) =>
  'name' in entity &&
  typeof entity.name === 'string' &&
  entity.name.toLowerCase().includes(term);

describe('soupFindFilters', () => {
  it('adds each listed kind its text predicate and names the kinds it cannot read', () => {
    const find = soupFindFilters(LIST_FILTERS, 'plan');

    expect(find?.filters.documentFilter).toEqual({
      and: {
        left: { literal: { owner: OWNER } },
        right: { literal: { nameContains: 'plan' } },
      },
    });
    // Chats have no text predicate: left out of the read, matched in the
    // loaded rows only.
    expect(find?.filters.chatFilter).toEqual({ literal: { chatId: NIL } });
    expect(find?.loadedOnlyKinds).toEqual(['chat']);
    // Kinds the list excludes stay excluded, untouched.
    expect(find?.filters.callFilter).toEqual(LIST_FILTERS.callFilter);
  });

  it('matches email by subject inside the list’s email tree', () => {
    const find = soupFindFilters(
      { ...LIST_FILTERS, emailFilter: { tree: { literal: { read: false } } } },
      'invoice'
    );

    expect(find?.filters.emailFilter).toEqual({
      tree: {
        and: {
          left: { literal: { read: false } },
          right: { literal: { subject: 'invoice' } },
        },
      },
    });
  });

  it('leaves the kinds a touched-by-me feed takes no filter for unfiltered', () => {
    const { channelFilter: _channels, ...recent } = LIST_FILTERS;
    const find = soupFindFilters(recent, 'plan', 'TOUCHED_BY_ME');

    // Channels come back unmatched and are matched by shown text instead.
    expect(find?.filters.channelFilter).toBeUndefined();
    expect(find?.filters.emailFilter).toEqual(LIST_FILTERS.emailFilter);
    expect(find?.loadedOnlyKinds).toEqual(['chat']);
  });

  it('reads nothing when no listed kind has a predicate', () => {
    expect(
      soupFindFilters(
        {
          ...LIST_FILTERS,
          documentFilter: { literal: { id: NIL } },
        },
        'plan'
      )
    ).toBeUndefined();
  });
});

describe('readSoupFindMatches', () => {
  it('reads the list from the cache when it evaluates the whole query', async () => {
    const requests: unknown[] = [];
    const ports: SoupFindPorts = {
      cacheHost: () => ({
        entityFilter: async (args): Promise<EntityFilterCacheResult> => {
          requests.push(args);
          return {
            kind: 'complete',
            revision: REVISION,
            keys: [
              'GraphqlSoupDocument:d1',
              'GraphqlSoupDocument:d2',
              'GraphqlSoupDocument:d3',
            ],
            optimistic: false,
          };
        },
        readRecordsByKeys: async ({ keys }) => ({
          revision: REVISION,
          records: keys.map((recordKey) => {
            const id = recordKey.split(':')[1] ?? '';
            return { recordKey, record: groupedDocument(id) };
          }),
        }),
      }),
      fetchFlat: async () => {
        throw new Error('the cache answered; the server is not read');
      },
      fetchGrouped: async () => {
        throw new Error('not grouped');
      },
      entityOf,
    };

    const result = await readSoupFindMatches({
      input: LIST_INPUT,
      term: 'plan',
      matches: titleContains('plan'),
      signal: new AbortController().signal,
      ports,
    });

    expect(result?.source).toBe('local');
    expect(result?.hits.map((hit) => hit.key)).toEqual(['d1', 'd3']);
    // The cache evaluates the list's own filters and sort, not a text query.
    expect(requests).toEqual([
      expect.objectContaining({
        filters: LIST_FILTERS,
        sortMethod: 'UPDATED_AT',
        sortDirection: 'DESC',
      }),
    ]);
  });

  it('pages the server read of the list query plus the predicate, in list order', async () => {
    const inputs: unknown[] = [];
    const ports: SoupFindPorts = {
      cacheHost: () => undefined,
      fetchFlat: async (input) => {
        inputs.push(input);
        if ('initial' in input) {
          return {
            items: [groupedDocument('d1')],
            nextCursor: 'page-2',
          };
        }
        return { items: [groupedDocument('d9')], nextCursor: null };
      },
      fetchGrouped: async () => {
        throw new Error('not grouped');
      },
      entityOf,
    };

    const result = await readSoupFindMatches({
      input: LIST_INPUT,
      term: 'plan',
      matches: titleContains('plan'),
      signal: new AbortController().signal,
      ports,
    });

    expect(result).toEqual({
      hits: [{ key: 'd1' }, { key: 'd9' }],
      source: 'server',
      loadedOnlyKinds: ['chat'],
      truncated: false,
    });
    expect(inputs[0]).toEqual({
      initial: expect.objectContaining({
        sortMethod: 'UPDATED_AT',
        limit: 500,
        filters: expect.objectContaining({
          documentFilter: {
            and: {
              left: { literal: { owner: OWNER } },
              right: { literal: { nameContains: 'plan' } },
            },
          },
        }),
      }),
    });
    expect(inputs[1]).toEqual({
      continuation: expect.objectContaining({ cursor: 'page-2' }),
    });
  });

  it('leaves a term shorter than three characters to the loaded rows', async () => {
    const ports: SoupFindPorts = {
      cacheHost: () => undefined,
      fetchFlat: async () => {
        throw new Error('a short term never reaches the server');
      },
      fetchGrouped: async () => {
        throw new Error('a short term never reaches the server');
      },
      entityOf,
    };

    const result = await readSoupFindMatches({
      input: LIST_INPUT,
      term: 'pl',
      matches: titleContains('pl'),
      signal: new AbortController().signal,
      ports,
    });

    expect(result).toBeUndefined();
  });

  it('reads a grouped list bin by bin, each hit naming its group', async () => {
    const ports: SoupFindPorts = {
      cacheHost: () => undefined,
      fetchFlat: async () => {
        throw new Error('grouped');
      },
      fetchGrouped: async (input) => {
        if ('initial' in input) {
          return [
            {
              key: 'todo',
              items: [groupedDocument('t1')],
              nextCursor: 'todo-2',
            },
            {
              key: 'done',
              items: [groupedDocument('t3')],
              nextCursor: null,
            },
          ];
        }
        return [
          {
            key: input.continuation.groupKey,
            items: [groupedDocument('t2')],
            nextCursor: null,
          },
        ];
      },
      entityOf,
    };

    const result = await readSoupFindMatches({
      input: {
        filters: LIST_FILTERS,
        groupBy: { field: 'ENTITY_TYPE' },
        sortMethod: 'UPDATED_AT',
      },
      term: 'plan',
      matches: titleContains('plan'),
      signal: new AbortController().signal,
      ports,
    });

    expect(result?.hits).toEqual([
      { key: 't1', group: 'todo' },
      { key: 't2', group: 'todo' },
      { key: 't3', group: 'done' },
    ]);
  });

  it('reads the cache once per open find and list, and matches later terms in memory', async () => {
    // At N and 2N rows: one evaluation and one read per 500 keys, then none.
    for (const size of [400, 800]) {
      const reads = { filters: 0, recordKeys: 0, batches: 0 };
      const keys = Array.from(
        { length: size },
        (_, i) => `GraphqlSoupDocument:n${i}`
      );
      const ports: SoupFindPorts = {
        cacheHost: () => ({
          entityFilter: async (): Promise<EntityFilterCacheResult> => {
            reads.filters += 1;
            return {
              kind: 'complete',
              revision: REVISION,
              keys,
              optimistic: false,
            };
          },
          readRecordsByKeys: async (args) => {
            reads.batches += 1;
            reads.recordKeys += args.keys.length;
            return {
              revision: REVISION,
              records: args.keys.map((recordKey) => ({
                recordKey,
                record: groupedDocument(recordKey.split(':')[1] ?? ''),
              })),
            };
          },
        }),
        fetchFlat: async () => {
          throw new Error('the cache answered; the server is not read');
        },
        fetchGrouped: async () => {
          throw new Error('not grouped');
        },
        entityOf: (record) => ({
          type: 'document',
          id: record.id,
          name: `Note ${record.id}`,
          ownerId: OWNER,
        }),
      };
      const session = { rows: new Map() };
      const find = (term: string) =>
        readSoupFindMatches({
          input: LIST_INPUT,
          term,
          matches: titleContains(term),
          signal: new AbortController().signal,
          ports,
          session,
        });

      const first = await find('n1');
      const second = await find('n12');

      expect(first?.hits.length).toBeGreaterThan(second?.hits.length ?? 0);
      expect(reads).toEqual({
        filters: 1,
        recordKeys: size,
        batches: Math.ceil(size / 500),
      });
    }
  });
});
