/**
 * @vitest-environment jsdom
 */

import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import type { InfiniteData } from '@tanstack/solid-query';
import { QueryClient } from '@tanstack/solid-query';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type * as ActiveQueries from '../graphql/active-queries';
import {
  clearOwnTouchFloors,
  hasOwnTouchFloor,
  resolveOwnTouch,
} from './own-touch';

let testQueryClient: QueryClient;

const refreshActiveGraphqlSoupQueriesMock = vi.hoisted(() => vi.fn());
vi.mock('../graphql/active-queries', async (importOriginal) => ({
  ...(await importOriginal<typeof ActiveQueries>()),
  refreshActiveGraphqlSoupQueries: refreshActiveGraphqlSoupQueriesMock,
}));

const insertIntoMissingSoupFeedsMock = vi.hoisted(() => vi.fn(async () => {}));
const canInsertIntoSoupFeedsMock = vi.hoisted(() =>
  vi.fn((_tag: string) => true)
);
vi.mock('../graphql/feed-inserts', () => ({
  canInsertIntoSoupFeeds: canInsertIntoSoupFeedsMock,
  insertIntoMissingSoupFeeds: insertIntoMissingSoupFeedsMock,
}));

vi.mock('../../client', () => ({
  get queryClient() {
    return testQueryClient;
  },
}));

import { soupKeys } from '../keys';
import {
  bumpSoupEntityTouchedAt,
  dropSearchEntities,
  dropSearchEntitiesNowAndWhenLoaded,
  hideSearchEntities,
  invalidateAllSoup,
  refetchSoupEntity,
  removeSearchEntities,
  searchEntityRestorePoint,
} from './operations';

// -- Fixtures --

function emailSearchResult(threadId: string): UnifiedSearchResponseItem {
  return {
    type: 'email',
    id: threadId,
    thread_id: threadId,
    link_id: 'link-1',
    owner_id: 'macro|owner@example.com',
    user_id: 'macro|owner@example.com',
    participants: [],
    email_message_search_results: [],
    created_at: '2026-12-01T00:00:00Z',
    updated_at: '2026-12-01T00:00:00Z',
    inbox_visible: true,
    is_draft: false,
    is_important: false,
    is_read: true,
  };
}

function mockSearchResult(type: string, id: string): UnifiedSearchResponseItem {
  switch (type) {
    case 'document':
      return {
        type: 'document',
        document_id: id,
      } as unknown as UnifiedSearchResponseItem;
    case 'chat':
      return {
        type: 'chat',
        chat_id: id,
      } as unknown as UnifiedSearchResponseItem;
    case 'channelMessage': {
      const [channelId, messageId] = id.split(':');
      return {
        type: 'channelMessage',
        channel_id: channelId,
        message_id: messageId,
      } as unknown as UnifiedSearchResponseItem;
    }
    case 'project':
      return { type: 'project', id } as unknown as UnifiedSearchResponseItem;
    case 'email':
      return emailSearchResult(id);
    default:
      throw new Error(`Unknown search type: ${type}`);
  }
}

function mockSearchCache(
  pages: UnifiedSearchResponseItem[][]
): InfiniteData<{ results: UnifiedSearchResponseItem[] }, unknown> {
  return {
    pages: pages.map((results) => ({ results })),
    pageParams: pages.map((_, i) => (i === 0 ? null : `cursor-${i}`)),
  };
}

const searchSeedKey = [...soupKeys.search._def, 'seed'];

function seedSearchQuery(
  data: InfiniteData<{ results: UnifiedSearchResponseItem[] }, unknown>
) {
  testQueryClient.setQueryData(searchSeedKey, data);
}

function getSearchQuery() {
  return testQueryClient.getQueryData<
    InfiniteData<{ results: UnifiedSearchResponseItem[] }, unknown>
  >(searchSeedKey);
}

/** The `where` a refresh call was given. */
function refreshWhere(call = 0) {
  const [{ where }] = refreshActiveGraphqlSoupQueriesMock.mock.calls[
    call
  ] as unknown as [{ where: (body: unknown) => boolean }];
  return where;
}

// -- Shared setup --

beforeEach(() => {
  vi.clearAllMocks();
  refreshActiveGraphqlSoupQueriesMock.mockResolvedValue(undefined);
  testQueryClient = new QueryClient({
    defaultOptions: {
      queries: { retry: false },
      mutations: { retry: false },
    },
  });
});

afterEach(() => {
  testQueryClient.clear();
  clearOwnTouchFloors();
});

// -- Tests --

describe('refetchSoupEntity', () => {
  it('refreshes the active GraphQL Soup queries a created entity can join', () => {
    refetchSoupEntity('task-1', 'document', { refreshGraphql: true });

    expect(refreshActiveGraphqlSoupQueriesMock).toHaveBeenCalledOnce();
    expect(insertIntoMissingSoupFeedsMock).not.toHaveBeenCalled();
    // A created document joins no provider folder, so Spam and Trash stay put;
    // without an insert, touched feeds are read again too.
    const where = refreshWhere();
    expect(where({ initial: { emailView: 'TRASH' } })).toBe(false);
    expect(where({ initial: { emailView: 'INBOX' } })).toBe(true);
    expect(where({ initial: { sortMethod: 'TOUCHED_BY_ME' } })).toBe(true);
  });

  it.each(['channelThread', 'agentSession', 'foreignEntity'] as const)(
    'reads touched feeds again for an own %s write, which cannot be inserted',
    (tag) => {
      canInsertIntoSoupFeedsMock.mockReturnValueOnce(false);

      refetchSoupEntity('entity-1', tag, {
        ownTouch: true,
        refreshGraphql: true,
      });

      expect(canInsertIntoSoupFeedsMock).toHaveBeenCalledWith(tag);
      expect(insertIntoMissingSoupFeedsMock).not.toHaveBeenCalled();
      expect(refreshActiveGraphqlSoupQueriesMock).toHaveBeenCalledOnce();
      // Every list the write can reach, touched feeds included; Spam and Trash
      // admit no created entity.
      const where = refreshWhere();
      expect(where({ initial: { sortMethod: 'TOUCHED_BY_ME' } })).toBe(true);
      expect(where({ initial: { emailView: 'SPAM' } })).toBe(false);
    }
  );

  it('inserts own-touch creations into GraphQL touched feeds', () => {
    refetchSoupEntity('doc-new', 'document', {
      ownTouch: true,
      refreshGraphql: true,
    });

    // The insert reads again the touched feeds it cannot reach.
    expect(insertIntoMissingSoupFeedsMock).toHaveBeenCalledWith(
      'document',
      'doc-new',
      'touched_by_me',
      {
        refresh: true,
        context: expect.objectContaining({ run: expect.any(Function) }),
      }
    );
    expect(hasOwnTouchFloor('doc-new')).toBe(true);
    const where = refreshWhere();
    expect(where({ initial: { sortMethod: 'TOUCHED_BY_ME' } })).toBe(false);
    expect(where({ initial: { sortMethod: 'UPDATED_AT' } })).toBe(true);
  });

  it('stamps and inserts an own touch without refreshing other lists', () => {
    refetchSoupEntity('doc-1', 'document', { ownTouch: true });

    expect(hasOwnTouchFloor('doc-1')).toBe(true);
    expect(insertIntoMissingSoupFeedsMock).toHaveBeenCalledWith(
      'document',
      'doc-1',
      'touched_by_me',
      expect.objectContaining({ refresh: false })
    );
    expect(refreshActiveGraphqlSoupQueriesMock).not.toHaveBeenCalled();
  });

  it('leaves a notification-only Team to its inbox feed', () => {
    refetchSoupEntity('team-1', 'team', {
      refreshGraphql: true,
      ownTouch: true,
    });

    expect(refreshActiveGraphqlSoupQueriesMock).not.toHaveBeenCalled();
    expect(insertIntoMissingSoupFeedsMock).not.toHaveBeenCalled();
    expect(hasOwnTouchFloor('team-1')).toBe(false);
  });
});

describe('invalidateAllSoup', () => {
  it('marks only the recently viewed lists stale', () => {
    const itemsKey = [...soupKeys.recentlyViewed._def, 'recent'];
    testQueryClient.setQueryData(itemsKey, { pages: [], pageParams: [] });
    testQueryClient.setQueryData(searchSeedKey, { pages: [], pageParams: [] });

    invalidateAllSoup();

    expect(testQueryClient.getQueryState(itemsKey)?.isInvalidated).toBe(true);
    expect(testQueryClient.getQueryState(searchSeedKey)?.isInvalidated).toBe(
      false
    );
  });
});

describe('removeSearchEntities', () => {
  it('handles agent-session results without treating them as legacy chats', () => {
    const session = {
      type: 'agentSession',
      id: 'session-1',
      name: 'Search verification',
      owner_id: 'macro|owner@example.com',
      bot_id: 'bot-1',
      created_at: '2026-09-11T00:00:00Z',
      updated_at: '2026-09-11T00:00:00Z',
      agent_session_search_results: [],
    } satisfies UnifiedSearchResponseItem;
    seedSearchQuery(
      mockSearchCache([[session, mockSearchResult('chat', 'chat-1')]])
    );

    const tx = removeSearchEntities(new Set(['session-1']));
    expect(getSearchQuery()!.pages[0].results).toEqual([
      mockSearchResult('chat', 'chat-1'),
    ]);
    tx.rollback();
    expect(getSearchQuery()!.pages[0].results[0]).toEqual(session);
  });

  it('keeps a result of a type this build does not know', () => {
    const fromNewerServer = JSON.parse('{"type":"newKind","id":"new-1"}');
    seedSearchQuery(
      mockSearchCache([
        [fromNewerServer, mockSearchResult('document', 'doc-1')],
      ])
    );

    removeSearchEntities(new Set(['doc-1']));

    expect(getSearchQuery()!.pages[0].results).toEqual([fromNewerServer]);
  });

  it('filters matching IDs from search results', () => {
    seedSearchQuery(
      mockSearchCache([
        [
          mockSearchResult('document', 'doc-1'),
          mockSearchResult('chat', 'chat-1'),
        ],
        [mockSearchResult('channelMessage', 'ch-1:msg-1')],
      ])
    );

    removeSearchEntities(new Set(['doc-1', 'ch-1:msg-1']));

    const cached = getSearchQuery()!;
    expect(cached.pages[0].results).toHaveLength(1);
    expect(cached.pages[0].results[0].type).toBe('chat');
    expect(cached.pages[1].results).toHaveLength(0);
  });

  it('keeps search results of other types with the same ID', () => {
    seedSearchQuery(
      mockSearchCache([
        [
          mockSearchResult('document', 'shared'),
          mockSearchResult('chat', 'shared'),
        ],
      ])
    );
    const transaction = removeSearchEntities(
      new Set(['shared']),
      (item) => item.type === 'document'
    );
    expect(getSearchQuery()!.pages[0].results.map((item) => item.type)).toEqual(
      ['chat']
    );
    transaction.rollback();
    expect(getSearchQuery()!.pages[0].results.map((item) => item.type)).toEqual(
      ['document', 'chat']
    );
  });

  it('rollback restores removed search results', () => {
    seedSearchQuery(
      mockSearchCache([
        [
          mockSearchResult('document', 'doc-1'),
          mockSearchResult('chat', 'chat-1'),
        ],
      ])
    );

    const tx = removeSearchEntities(new Set(['doc-1']));
    expect(getSearchQuery()!.pages[0].results).toHaveLength(1);

    tx.rollback();
    const restored = getSearchQuery()!;
    expect(restored.pages[0].results).toHaveLength(2);
  });
});

type SearchData = InfiniteData<
  { results: UnifiedSearchResponseItem[] },
  unknown
>;

/** Starts a search loading; it lands when answered. */
function loadSearch(queryKey = searchSeedKey) {
  let answer = (_data: SearchData) => {};
  const loaded = testQueryClient.fetchQuery({
    queryKey,
    queryFn: () =>
      new Promise<SearchData>((resolve) => {
        answer = resolve;
      }),
  });
  return { answer: (data: SearchData) => answer(data), loaded };
}

const loadingKey = [...soupKeys.search._def, 'loading'];

function searchResults(queryKey: readonly unknown[]) {
  return testQueryClient
    .getQueryData<SearchData>(queryKey)
    ?.pages.map((page) => page.results);
}

describe('dropSearchEntitiesNowAndWhenLoaded', () => {
  const thread = mockSearchResult('email', 'thread-1');
  const doc = mockSearchResult('document', 'doc-1');

  it('drops the entities now and again from a search that lands later', async () => {
    seedSearchQuery(mockSearchCache([[thread, doc]]));
    const search = loadSearch();

    dropSearchEntitiesNowAndWhenLoaded(new Set(['thread-1']));
    expect(getSearchQuery()!.pages[0].results).toEqual([doc]);

    // Read before the drop, the response still lists the thread.
    search.answer(mockSearchCache([[thread, doc]]));
    await search.loaded;
    expect(getSearchQuery()!.pages[0].results).toEqual([doc]);
  });
});

describe('hideSearchEntities', () => {
  const thread = mockSearchResult('email', 'thread-1');
  const sameIdDoc = mockSearchResult('document', 'thread-1');
  const doc = mockSearchResult('document', 'doc-1');

  it('takes the entities out now and from a search that lands later, and puts each back', async () => {
    seedSearchQuery(mockSearchCache([[doc, thread, sameIdDoc]]));
    const search = loadSearch(loadingKey);

    const hidden = hideSearchEntities(new Set(['thread-1']), 'email');
    expect(searchResults(searchSeedKey)).toEqual([[doc, sameIdDoc]]);

    // Read before the Trash, the response still lists the thread.
    search.answer(mockSearchCache([[thread], [doc]]));
    await search.loaded;
    expect(searchResults(loadingKey)).toEqual([[], [doc]]);

    hidden.restore();
    expect(searchResults(searchSeedKey)).toEqual([[doc, thread, sameIdDoc]]);
    expect(searchResults(loadingKey)).toEqual([[thread], [doc]]);
  });

  it('puts back the copy a search refetched during the Trash returned', async () => {
    const refetched = { ...thread, is_read: false };
    seedSearchQuery(mockSearchCache([[thread, doc]]));
    const search = loadSearch();

    const hidden = hideSearchEntities(new Set(['thread-1']), 'email');
    search.answer(mockSearchCache([[doc, refetched]]));
    await search.loaded;
    expect(searchResults(searchSeedKey)).toEqual([[doc]]);

    hidden.restore();
    expect(searchResults(searchSeedKey)).toEqual([[doc, refetched]]);
  });

  it('reads again the searches it took them from, including one that landed later', async () => {
    seedSearchQuery(mockSearchCache([[thread]]));
    const search = loadSearch(loadingKey);
    const hidden = hideSearchEntities(new Set(['thread-1']), 'email');
    search.answer(mockSearchCache([[thread]]));
    await search.loaded;

    hidden.refresh();

    expect(testQueryClient.getQueryState(searchSeedKey)?.isInvalidated).toBe(
      true
    );
    expect(testQueryClient.getQueryState(loadingKey)?.isInvalidated).toBe(true);
  });

  it('leaves a search that lands after the restore as it is', async () => {
    const search = loadSearch(loadingKey);

    const hidden = hideSearchEntities(new Set(['thread-1']), 'email');
    hidden.restore();

    search.answer(mockSearchCache([[thread, doc]]));
    await search.loaded;
    expect(searchResults(loadingKey)).toEqual([[thread, doc]]);
  });
});

describe('searchEntityRestorePoint', () => {
  it('puts results a deletion dropped back where they were', () => {
    const listed = [
      [
        mockSearchResult('document', 'doc-1'),
        mockSearchResult('email', 'thread-1'),
        mockSearchResult('email', 'thread-2'),
      ],
      [
        mockSearchResult('email', 'thread-3'),
        mockSearchResult('chat', 'chat-1'),
      ],
    ];
    seedSearchQuery(mockSearchCache(listed));
    const threads = new Set(['thread-1', 'thread-2', 'thread-3']);
    const point = searchEntityRestorePoint(threads, 'email');

    dropSearchEntities(threads);
    expect(getSearchQuery()!.pages.map((page) => page.results)).toEqual([
      [mockSearchResult('document', 'doc-1')],
      [mockSearchResult('chat', 'chat-1')],
    ]);

    point.restore();
    expect(getSearchQuery()!.pages.map((page) => page.results)).toEqual(listed);
  });

  it('leaves a search that still lists the results, or never did, as it is', () => {
    seedSearchQuery(
      mockSearchCache([
        [
          mockSearchResult('email', 'thread-1'),
          mockSearchResult('document', 'thread-2'),
        ],
      ])
    );
    const point = searchEntityRestorePoint(
      new Set(['thread-1', 'thread-2']),
      'email'
    );
    const before = getSearchQuery();

    point.restore();

    expect(getSearchQuery()).toBe(before);
  });

  it('reads again only the searches that held the results', () => {
    const otherKey = [...soupKeys.search._def, 'other'];
    seedSearchQuery(mockSearchCache([[mockSearchResult('email', 'thread-1')]]));
    testQueryClient.setQueryData(
      otherKey,
      mockSearchCache([[mockSearchResult('email', 'thread-9')]])
    );
    const point = searchEntityRestorePoint(new Set(['thread-1']), 'email');

    point.refresh();

    expect(testQueryClient.getQueryState(searchSeedKey)?.isInvalidated).toBe(
      true
    );
    expect(testQueryClient.getQueryState(otherKey)?.isInvalidated).toBe(false);
  });
});

describe('bumpSoupEntityTouchedAt', () => {
  it('stamps the floor GraphQL Soup lists read', () => {
    expect(bumpSoupEntityTouchedAt('doc-graphql')).toBeUndefined();

    expect(hasOwnTouchFloor('doc-graphql')).toBe(true);
    expect(resolveOwnTouch('doc-graphql', '2020-01-01T00:00:00Z')).not.toBe(
      '2020-01-01T00:00:00Z'
    );
  });
});
