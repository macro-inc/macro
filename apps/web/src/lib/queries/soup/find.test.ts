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
  createSoupFindPager,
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

/** Fake reads that fail the test if they are used. */
const UNUSED: Omit<SoupFindPorts, 'entityOf'> = {
  cacheHost: () => undefined,
  fetchFlat: async () => {
    throw new Error('the server is not read');
  },
  fetchGrouped: async () => {
    throw new Error('not grouped');
  },
};

/**
 * A cache that evaluates the list as `size` documents, every `every`th of
 * them titled with the term, counting its evaluations and record reads.
 */
function fakeCache(size: number, every: number) {
  const reads = { filters: [] as number[], recordKeys: [] as number[] };
  const keys = Array.from(
    { length: size },
    (_, i) => `GraphqlSoupDocument:n${i}`
  );
  const ports: SoupFindPorts = {
    ...UNUSED,
    cacheHost: () => ({
      entityFilter: async (args): Promise<EntityFilterCacheResult> => {
        reads.filters.push(args.limit);
        return {
          kind: 'complete',
          revision: REVISION,
          keys: keys.slice(0, args.limit),
          optimistic: false,
        };
      },
      readRecordsByKeys: async (args) => {
        reads.recordKeys.push(args.keys.length);
        return {
          revision: REVISION,
          records: args.keys.map((recordKey) => ({
            recordKey,
            record: groupedDocument(recordKey.split(':')[1] ?? ''),
          })),
        };
      },
    }),
    entityOf: (record) => ({
      type: 'document',
      id: record.id,
      name: Number(record.id.slice(1)) % every === 0 ? 'Plan' : 'Other',
      ownerId: OWNER,
    }),
  };
  return { ports, reads };
}

const signal = () => new AbortController().signal;

describe('createSoupFindPager', () => {
  it('pages the cache a window of at most 500 rows at a time, never the whole list', async () => {
    // At N and 2N rows the first page reads the same windows: it stops at a
    // page of matches, however long the list is.
    for (const size of [20_000, 40_000]) {
      const cache = fakeCache(size, 10);
      const pager = createSoupFindPager({
        input: LIST_INPUT,
        term: 'plan',
        matches: titleContains('plan'),
        ports: cache.ports,
      });

      const first = await pager.next(signal());
      expect(first?.hits.length).toBe(100);
      expect(first?.hasMore).toBe(true);
      expect(first?.source).toBe('local');
      expect(cache.reads.recordKeys).toEqual([500, 500]);
      expect(cache.reads.filters).toEqual([500, 1000]);

      const second = await pager.next(signal());
      expect(second?.hits.length).toBe(200);
      expect(cache.reads.recordKeys).toEqual([500, 500, 500, 500]);
    }
  });

  it('reads a few windows per page when matches are rare, and says when the list ends', async () => {
    const cache = fakeCache(1200, 1000);
    const pager = createSoupFindPager({
      input: LIST_INPUT,
      term: 'plan',
      matches: titleContains('plan'),
      ports: cache.ports,
    });

    const first = await pager.next(signal());

    expect(first?.hits.map((hit) => hit.key)).toEqual(['n0', 'n1000']);
    expect(first?.hasMore).toBe(false);
    expect(cache.reads.recordKeys).toEqual([500, 500, 200]);
  });

  it('pages the server read of the list query plus the predicate, a page per step', async () => {
    const inputs: unknown[] = [];
    const pager = createSoupFindPager({
      input: LIST_INPUT,
      term: 'plan',
      matches: titleContains('plan'),
      ports: {
        ...UNUSED,
        entityOf,
        fetchFlat: async (input) => {
          inputs.push(input);
          if ('initial' in input) {
            return { items: [groupedDocument('d1')], nextCursor: 'page-2' };
          }
          return { items: [groupedDocument('d9')], nextCursor: null };
        },
      },
    });

    const first = await pager.next(signal());
    expect(first).toEqual({
      hits: [{ key: 'd1' }],
      hasMore: true,
      source: 'server',
      loadedOnlyKinds: ['chat'],
    });
    expect(inputs).toEqual([
      {
        initial: expect.objectContaining({
          sortMethod: 'UPDATED_AT',
          limit: 100,
          filters: expect.objectContaining({
            documentFilter: {
              and: {
                left: { literal: { owner: OWNER } },
                right: { literal: { nameContains: 'plan' } },
              },
            },
          }),
        }),
      },
    ]);

    const second = await pager.next(signal());
    expect(second?.hits).toEqual([{ key: 'd1' }, { key: 'd9' }]);
    expect(second?.hasMore).toBe(false);
    expect(inputs[1]).toEqual({
      continuation: expect.objectContaining({ cursor: 'page-2' }),
    });
  });

  it('keeps its place when a read is aborted', async () => {
    const abort = new AbortController();
    let reads = 0;
    const pager = createSoupFindPager({
      input: LIST_INPUT,
      term: 'plan',
      matches: titleContains('plan'),
      ports: {
        ...UNUSED,
        entityOf,
        fetchFlat: async () => {
          reads += 1;
          abort.abort();
          return { items: [groupedDocument('d1')], nextCursor: null };
        },
      },
    });

    expect(await pager.next(abort.signal)).toBeUndefined();
    expect(pager.snapshot()).toBeUndefined();
    expect((await pager.next(signal()))?.hits).toEqual([{ key: 'd1' }]);
    expect(reads).toBe(2);
  });

  it('leaves a term shorter than three characters to the loaded rows', async () => {
    const pager = createSoupFindPager({
      input: LIST_INPUT,
      term: 'pl',
      matches: titleContains('pl'),
      ports: { ...UNUSED, entityOf },
    });

    expect(await pager.next(signal())).toBeUndefined();
  });

  it('reads a grouped list bin by bin, each hit naming its group', async () => {
    const pager = createSoupFindPager({
      input: {
        filters: LIST_FILTERS,
        groupBy: { field: 'ENTITY_TYPE' },
        sortMethod: 'UPDATED_AT',
      },
      term: 'plan',
      matches: titleContains('plan'),
      ports: {
        ...UNUSED,
        entityOf,
        fetchGrouped: async (input) => {
          if ('initial' in input) {
            return [
              {
                key: 'todo',
                items: [groupedDocument('t1')],
                nextCursor: 'todo-2',
              },
              { key: 'done', items: [groupedDocument('t3')], nextCursor: null },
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
      },
    });

    const first = await pager.next(signal());
    expect(first?.hasMore).toBe(true);
    const second = await pager.next(signal());

    expect(second?.hits).toEqual([
      { key: 't1', group: 'todo' },
      { key: 't2', group: 'todo' },
      { key: 't3', group: 'done' },
    ]);
    expect(second?.hasMore).toBe(false);
  });
});
