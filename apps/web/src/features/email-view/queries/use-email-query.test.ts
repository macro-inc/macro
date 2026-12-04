import type { LocalDraft } from '@app/features/email-compose/core/local-draft';
import type { EmailEntity } from '@entity/types/entity';
import {
  emailFolderWrite,
  holdEmailRestore,
} from '@queries/email/trash-visibility';
import { type SoupItemsQuery, useSoupItemsQuery } from '@queries/soup/items';
import type { useSearchSoupQuery } from '@queries/soup/search';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { batch, createEffect, createRoot, createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { EmailTab } from '../types';
import {
  EMPTY_PAGES_LOAD_MORE_LABEL,
  MAX_PAGES_PER_LOAD,
} from './advance-empty-pages';
import { buildEmailSoupInput } from './email-query';
import {
  type EmailDataSource,
  type EmailDataSourceInput,
  type EmailDataSourceItem,
  useEmailDataSource,
} from './use-email-query';

const localDrafts = vi.hoisted(() => ({ read: (): LocalDraft[] => [] }));
// A test can swap in signals for the label list.
const labelCatalog = vi.hoisted(() => ({
  fetched: (): boolean => true,
  labels: (): { id: string; storedName: string }[] => [],
}));
vi.mock('@queries/email/label-names', () => ({
  useEmailInboxLabels: () => () => labelCatalog.labels(),
  useEmailLabelsFetched: () => () => labelCatalog.fetched(),
}));
vi.mock('@queries/email/local-draft-source', async () => ({
  ...(await import('@queries/email/local-draft-entities')),
  createLocalDraftSource: (enabled: () => boolean) => ({
    drafts: () => (enabled() ? localDrafts.read() : []),
    ready: () => true,
  }),
}));

const searchQueryMock = vi.hoisted(() => vi.fn());
const favoritesQueryMock = vi.hoisted(() => vi.fn());
vi.mock('@queries/favorites/favorites', () => ({
  useFavoritesQuery: favoritesQueryMock,
}));
const scheduledRows = vi.hoisted(() => ({
  current: [] as EmailDataSourceItem[],
}));

vi.mock('@app/features/soup', async () => ({
  ...(await import('@app/features/soup/filters')),
  ...(await import('@app/features/soup/collection/rows')),
  ...(await import('@app/features/soup/collection/row-store')),
  ...(await import('@app/features/soup/search/create-search-state')),
}));
// Exercise query transitions without loading UI barrels or the local-search provider.
vi.mock('@entity', async () => ({
  ...(await import('@entity/types/entity')),
  ...(await import('@entity/utils/notification')),
  ...(await import('@entity/utils/task-properties')),
  ...(await import('@entity/utils/company-properties')),
}));
vi.mock('@app/features/soup/search/context', () => ({
  useOptionalSearchContext: () => undefined,
}));
vi.mock('@notifications', async () => await import('@notifications/types'));
vi.mock('@queries/soup/search', () => ({
  validateSearchServiceText: (text: string) =>
    text.replaceAll('"', '').trim().length > 0,
  useSearchSoupQuery: searchQueryMock,
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => ({ notificationsByEntity: () => ({}) }),
}));
// A test can swap in a signal to change the signed-in account.
const viewer = vi.hoisted(() => ({
  current: (): string | undefined => 'alice',
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => viewer.current(),
}));
vi.mock('@queries/soup/items', () => ({ useSoupItemsQuery: vi.fn() }));
vi.mock('./use-scheduled-email-source', () => ({
  useScheduledEmailSource: () => ({
    items: () => scheduledRows.current,
    isLoading: () => false,
    isFetching: () => false,
    error: () => undefined,
    hasMore: () => false,
    isLoadingMore: () => false,
    loadMore: async () => {},
    refresh: async () => {},
  }),
}));
const focusRows = vi.hoisted(() => ({
  current: [] as import('./use-email-query').EmailDataSourceItem[],
}));
const focusThreadIds = vi.hoisted(() => ({ current: [] as string[] }));
vi.mock('./use-focus-email-source', () => ({
  useFocusEmailSource: () => ({
    threadIds: () => focusThreadIds.current,
    items: () => focusRows.current,
    isLoading: () => false,
    isFetching: () => false,
    error: () => undefined,
    hasMore: () => false,
    isLoadingMore: () => false,
    loadMore: async () => {},
    refresh: async () => {},
  }),
}));
vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));

function email(id: string): EmailEntity {
  return {
    type: 'email',
    id,
    name: id,
    ownerId: 'alice',
    linkId: 'inbox-a',
    isRead: false,
    isDraft: false,
    isImportant: true,
    done: false,
    updatedAt: new Date('2026-09-21T12:00:00Z'),
  };
}

const ids = (source: EmailDataSource) =>
  source
    .items()
    .flatMap((row) => (row.kind === 'entity' ? [row.entity.id] : []));
const doneFlags = (source: EmailDataSource) =>
  source
    .items()
    .flatMap((row) =>
      row.kind === 'entity' && row.entity.type === 'email'
        ? [row.entity.done]
        : []
    );

let dispose: (() => void) | undefined;
function mount(search = '', keepRowsWhileSearching = false) {
  return createRoot((cleanup) => {
    dispose = cleanup;
    const [state, setState] = createStore<EmailDataSourceInput>({
      tab: 'noise',
      search,
      searchScope: 'all',
      inboxIds: ['inbox-a'],
      facets: {},
      focusSort: 'importance',
    });
    const [entities, setDiscoveryEntities] = createSignal([email('noise')]);
    const [retainedEntities, setRetainedEntities] = createSignal([
      email('noise'),
    ]);
    const [retentionLoading, setRetentionLoading] = createSignal(false);
    const setEntities = (rows: EmailEntity[]) =>
      batch(() => {
        setDiscoveryEntities(rows);
        setRetainedEntities(rows);
      });
    const [loading, setLoading] = createSignal(false);
    const [paused, setPaused] = createSignal(false);
    const [placeholder, setPlaceholder] = createSignal(false);
    const [fetching, setFetching] = createSignal(false);
    const [tagSetsReady, setTagSetsReady] = createSignal(true);
    const [favoriteIds, setFavoriteIds] = createSignal<string[] | undefined>(
      []
    );
    const [favoritesError, setFavoritesError] = createSignal<Error>();
    favoritesQueryMock.mockReturnValue({
      get isSuccess() {
        return favoriteIds() !== undefined && !favoritesError();
      },
      get isError() {
        return !!favoritesError();
      },
      get error() {
        return favoritesError();
      },
      get data() {
        if (favoriteIds() === undefined)
          throw new Error('Read pending favorites');
        return { favorites: favoriteIds()!.map((entityId) => ({ entityId })) };
      },
      refetch: vi.fn(async () => {}),
    });
    const [searchEntities, setSearchDiscoveryEntities] = createSignal([
      email('search'),
    ]);
    const [retainedSearchEntities, setRetainedSearchEntities] = createSignal([
      email('search'),
    ]);
    const setSearchEntities = (rows: EmailEntity[]) =>
      batch(() => {
        setSearchDiscoveryEntities(rows);
        setRetainedSearchEntities(rows);
      });
    const [searchHasMore, setSearchHasMore] = createSignal(true);
    const [listHasMore, setListHasMore] = createSignal(true);
    const listNext = vi.fn(async () => {});
    const [searchFetching, setSearchFetching] = createSignal(false);
    const [searchUnanswered, setSearchUnanswered] = createSignal(false);
    const [searchPaging, setSearchPaging] = createSignal(false);
    const searchNext = vi.fn(async () => {
      setSearchHasMore(false);
    });
    const searchRefetch = vi.fn(async () => {});
    const retainedSearchRefetch = vi.fn(async () => {});
    let searchCount = 0;
    searchQueryMock.mockImplementation(
      (
        _args: Parameters<typeof useSearchSoupQuery>[0],
        options: Parameters<typeof useSearchSoupQuery>[1]
      ) => {
        const discovery = searchCount++ === 0;
        return {
          get data() {
            if (!discovery && retentionLoading())
              throw new Error('Read pending retained search');
            return discovery ? searchEntities() : retainedSearchEntities();
          },
          get isEnabled() {
            return options?.().enabled ?? true;
          },
          get isSuccess() {
            return discovery ? !searchUnanswered() : !retentionLoading();
          },
          isPlaceholderData: false,
          get isFetching() {
            return discovery && searchFetching();
          },
          get isFetchingNextPage() {
            return discovery && searchPaging();
          },
          get hasNextPage() {
            return discovery && searchHasMore();
          },
          error: null,
          fetchNextPage: searchNext,
          refetch: discovery ? searchRefetch : retainedSearchRefetch,
        };
      }
    );
    const query: SoupItemsQuery = {
      get data() {
        if (loading() || paused()) throw new Error('Read pending query data');
        if (state.tab === 'scheduled' || state.tab === 'reminders')
          throw new Error('Read disabled native email query');
        return { entities: entities(), groups: undefined };
      },
      get isPending() {
        return loading() || paused();
      },
      get isLoading() {
        return loading();
      },
      get hasPageData() {
        return !loading() && !paused();
      },
      get isPlaceholderData() {
        return placeholder();
      },
      get isFetching() {
        return fetching();
      },
      error: null,
      get hasNextPage() {
        return listHasMore();
      },
      isFetchingNextPage: false,
      isFetchNextPageError: false,
      isEnabled: true,
      fetchNextPage: listNext,
      refetch: vi.fn(async () => {}),
      refresh: vi.fn(async () => {}),
      resetToInitialPage: vi.fn(),
    };
    const extraLists: {
      query: SoupItemsQuery;
      setError: (error?: Error) => void;
      setMissing: (missing: boolean) => void;
    }[] = [];
    let listCount = 0;
    vi.mocked(useSoupItemsQuery).mockImplementation(() => {
      if (listCount++ === 0) return query;
      const [lookupError, setError] = createSignal<Error>();
      const [missing, setMissing] = createSignal(false);
      const lookup: SoupItemsQuery = {
        isFetching: false,
        get hasPageData() {
          return !retentionLoading() && !missing();
        },
        get error() {
          return lookupError() ?? null;
        },
        hasNextPage: false,
        isFetchingNextPage: false,
        isFetchNextPageError: false,
        isEnabled: true,
        fetchNextPage: vi.fn(async () => {}),
        refetch: vi.fn(async () => {}),
        refresh: vi.fn(async () => {}),
        resetToInitialPage: vi.fn(),
        get data() {
          if (retentionLoading()) throw new Error('Read pending retained mail');
          return missing()
            ? undefined
            : { entities: retainedEntities(), groups: undefined };
        },
        get isPending() {
          return retentionLoading();
        },
        get isLoading() {
          return retentionLoading();
        },
        isPlaceholderData: false,
      };
      extraLists.push({ query: lookup, setError, setMissing });
      return lookup;
    });
    const source = useEmailDataSource(state, {
      tagSets: () => [],
      tagSetsReady,
      keepRowsWhileSearching: () => keepRowsWhileSearching,
    });
    return {
      source,
      query,
      extraLists,
      searchNext,
      listNext,
      setListHasMore,
      setSearchHasMore,
      setSearchFetching,
      setSearchUnanswered,
      setSearchPaging,
      setState,
      setEntities,
      setDiscoveryEntities,
      setRetainedEntities,
      setRetentionLoading,
      setLoading,
      setPaused,
      setPlaceholder,
      setFetching,
      setTagSetsReady,
      setFavoriteIds,
      setFavoritesError,
      searchEntities,
      setSearchEntities,
      setSearchDiscoveryEntities,
      setRetainedSearchEntities,
      searchRefetch,
      retainedSearchRefetch,
    };
  });
}

describe('Email list query transitions', () => {
  it('keeps the rows on screen as previous rows while a search loads', () => {
    vi.useFakeTimers();
    try {
      const root = mount('', true);
      expect(ids(root.source)).toEqual(['noise']);

      root.setSearchFetching(true);
      root.setState('search', 'budget');
      vi.advanceTimersByTime(1000);
      expect(ids(root.source)).toEqual(['noise']);
      expect(root.source.showsPreviousRows?.()).toBe(true);
      expect(root.source.isLoading()).toBe(false);

      // The request has settled its debounce but not started: nothing is
      // fetching, and the rows still must not blank.
      root.setSearchUnanswered(true);
      root.setSearchFetching(false);
      expect(ids(root.source)).toEqual(['noise']);
      expect(root.source.showsPreviousRows?.()).toBe(true);

      root.setSearchUnanswered(false);
      expect(ids(root.source)).toEqual(['search']);
      expect(root.source.showsPreviousRows?.()).toBe(false);

      // Loading a further page of the same search is not a new wait.
      batch(() => {
        root.setSearchPaging(true);
        root.setSearchFetching(true);
      });
      expect(ids(root.source)).toEqual(['search']);
      expect(root.source.showsPreviousRows?.()).toBe(false);
      batch(() => {
        root.setSearchPaging(false);
        root.setSearchFetching(false);
      });

      // Another tab's rows are never shown under this one's name.
      root.setSearchFetching(true);
      root.setState('tab', 'important');
      expect(ids(root.source)).toEqual([]);
      expect(root.source.isLoading()).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });

  it('never keeps rows from another account while a search loads', () => {
    vi.useFakeTimers();
    const [account, setAccount] = createSignal<string | undefined>('alice');
    viewer.current = account;
    try {
      const root = mount('', true);
      root.setSearchFetching(true);
      root.setState('search', 'budget');
      vi.advanceTimersByTime(1000);
      expect(ids(root.source)).toEqual(['noise']);
      expect(root.source.showsPreviousRows?.()).toBe(true);

      setAccount('bob');

      expect(ids(root.source)).toEqual([]);
      expect(root.source.showsPreviousRows?.()).toBe(false);
      expect(root.source.isLoading()).toBe(true);
    } finally {
      viewer.current = () => 'alice';
      vi.useRealTimers();
    }
  });

  it('blanks the list while a search loads unless rows are kept', () => {
    vi.useFakeTimers();
    try {
      const root = mount('');
      root.setSearchFetching(true);
      root.setState('search', 'budget');
      vi.advanceTimersByTime(1000);

      expect(ids(root.source)).toEqual([]);
      expect(root.source.showsPreviousRows?.()).toBe(false);
      expect(root.source.isLoading()).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });

  const alias = { inboxId: 'inbox-a', emailAddress: 'resident@example.com' };

  it.each(['spam', 'trash'] as const)(
    "ignores stale search and lists %s without another view's rows",
    (tab) => {
      const root = mount('invoice');
      root.setState({ tab, facets: { read: ['unread'] } });
      root.setEntities([email('folder-result')]);
      expect(ids(root.source)).toEqual(['folder-result']);
      for (const [, options] of vi.mocked(useSoupItemsQuery).mock.calls) {
        const settings = options?.();
        expect(settings?.keepPreviousData).toBe(false);
        expect(settings?.graphqlProjection).toBe('mail-folder');
      }
      for (const [, options] of searchQueryMock.mock.calls) {
        expect(options().enabled).toBe(false);
      }
    }
  );

  it('refreshes the current alias membership readers after refreshing search, but not inactive readers', async () => {
    const root = mount('invoice');
    root.setSearchHasMore(false);
    root.setRetainedEntities([email('search')]);
    root.setState('aliasFilter', alias);
    expect(ids(root.source)).toEqual(['search']);
    const oldReader = root.extraLists[0].query;
    root.searchRefetch.mockImplementation(async () => {
      root.setSearchFetching(true);
      await Promise.resolve();
      root.setSearchFetching(false);
    });
    await root.source.refresh();
    const activeReader = root.extraLists.at(-1)!.query;
    expect(activeReader).not.toBe(oldReader);
    expect(activeReader.refresh).toHaveBeenCalledOnce();
    expect(oldReader.refresh).not.toHaveBeenCalled();
    root.setState('aliasFilter', undefined);
    await root.source.refresh();
    expect(activeReader.refresh).toHaveBeenCalledOnce();
  });

  it('checks alias hits against the list of the view the search names', () => {
    const root = mount('invoice');
    root.setState('searchScope', 'sent');
    root.setState('aliasFilter', alias);
    const membership = vi
      .mocked(useSoupItemsQuery)
      .mock.calls.at(-1)![0] as () => SoupInitialInput | undefined;
    expect(membership()?.emailView).toBe('SENT');

    root.setState('searchScope', 'all');
    expect(membership()?.emailView).toBe('ALL');
  });

  it('retains rows and exposes a failed retained alias read until an explicit retry', async () => {
    const root = mount('invoice');
    root.setSearchHasMore(false);
    root.setRetainedEntities([email('search')]);
    batch(() => {
      root.setState('aliasFilter', alias);
      root.setState('facets', { read: ['unread'] });
    });
    expect(ids(root.source)).toEqual(['search']);
    const retained = root.extraLists.at(-1)!;
    batch(() => {
      retained.setError(new Error('Alias membership unavailable'));
      retained.setMissing(true);
    });
    expect(root.source.error()).toEqual(
      new Error('Alias membership unavailable')
    );
    expect(ids(root.source)).toEqual(['search']);
    vi.mocked(retained.query.refresh).mockImplementation(async () => {
      retained.setError(undefined);
      retained.setMissing(false);
    });
    await root.source.refresh();
    expect(retained.query.refresh).toHaveBeenCalledOnce();
    expect(root.retainedSearchRefetch).toHaveBeenCalledOnce();
    expect(root.source.error()).toBeUndefined();
  });

  it('advances sparse alias search pages and waits for membership before fetching again', async () => {
    const root = mount('invoice');
    root.setRetainedEntities([]);
    root.searchNext
      .mockImplementationOnce(async () => {
        root.setSearchEntities([email('search'), email('still-unmatched')]);
        root.setRetainedEntities([]);
        root.setRetentionLoading(true);
      })
      .mockImplementationOnce(async () => {
        root.setSearchEntities([
          email('search'),
          email('still-unmatched'),
          email('match'),
        ]);
        root.setRetainedEntities([email('match')]);
        root.setSearchHasMore(false);
      });
    root.setState('aliasFilter', alias);
    await vi.waitFor(() => expect(root.searchNext).toHaveBeenCalledOnce());
    expect(root.source.isLoading()).toBe(true);
    expect(ids(root.source)).toEqual([]);
    root.setRetentionLoading(false);
    await vi.waitFor(() => expect(ids(root.source)).toEqual(['match']));
    expect(root.searchNext).toHaveBeenCalledTimes(2);
    expect(root.source.hasMore()).toBe(false);
  });

  it('stops sparse alias search on exhaustion rather than looping an empty result', async () => {
    const root = mount('invoice');
    root.setRetainedEntities([]);
    root.setState('aliasFilter', alias);
    await vi.waitFor(() => expect(root.source.hasMore()).toBe(false));
    expect(root.searchNext).toHaveBeenCalledOnce();
    expect(ids(root.source)).toEqual([]);
    expect(root.source.isLoading()).toBe(false);
  });
  beforeEach(() => {
    localDrafts.read = () => [];
    vi.clearAllMocks();
    favoritesQueryMock.mockReturnValue({
      isSuccess: true,
      isError: false,
      data: { favorites: [] },
      error: null,
      refetch: vi.fn(async () => {}),
    });
    scheduledRows.current = [];
    focusRows.current = [];
  });
  afterEach(() => dispose?.());

  it('uses a stable Soup filter and renders without a separate favorites response', () => {
    const { source, setState, setEntities, setFavoriteIds, setFavoritesError } =
      mount();
    setFavoriteIds(undefined);
    setState('tab', 'favorites');
    setEntities([{ ...email('starred'), isFavorited: true }]);
    const args = vi.mocked(useSoupItemsQuery).mock.calls[0][0];
    const original = JSON.stringify(args());
    expect(source.isLoading()).toBe(false);
    expect(ids(source)).toEqual(['starred']);
    expect(args()?.filters?.favoritesOnly).toBe(true);
    expect(vi.mocked(useSoupItemsQuery).mock.calls[0][1]?.().enabled).toBe(
      true
    );
    setFavoriteIds([]);
    expect(JSON.stringify(args())).toBe(original);
    expect(ids(source)).toEqual(['starred']);
    setFavoritesError(new Error('Favorites unavailable'));
    expect(source.error()).toBeUndefined();
    expect(ids(source)).toEqual(['starred']);
  });

  it('removes only the unfavorited row and restores it on rollback without loading', () => {
    const { source, setState, setEntities } = mount();
    setState('tab', 'favorites');
    const first = { ...email('first'), isFavorited: true };
    const second = { ...email('second'), isFavorited: true };
    setEntities([first, second]);
    const args = vi.mocked(useSoupItemsQuery).mock.calls[0][0];
    const original = JSON.stringify(args());
    expect(ids(source)).toEqual(['first', 'second']);
    setEntities([{ ...first, isFavorited: false }, second]);
    expect(ids(source)).toEqual(['second']);
    expect(source.isLoading()).toBe(false);
    expect(JSON.stringify(args())).toBe(original);
    setEntities([first, second]);
    expect(ids(source)).toEqual(['first', 'second']);
    expect(source.isLoading()).toBe(false);
  });

  it('lists the scheduled source on the Scheduled tab instead of soup rows', () => {
    scheduledRows.current = [
      {
        kind: 'entity',
        id: 'scheduled-row',
        entity: {
          ...email('scheduled'),
          isDraft: true,
          scheduledSendTime: '2026-09-27T12:00:00Z',
        },
      } as EmailDataSourceItem,
    ];
    const { source, setState } = mount();
    expect(ids(source)).toEqual(['noise']);

    setState('tab', 'scheduled');
    expect(ids(source)).toEqual(['scheduled']);
    expect(source.hasMore()).toBe(false);

    setState('tab', 'noise');
    expect(ids(source)).toEqual(['noise']);
  });

  it('lists the Focus source on the Focus tab and pauses Soup discovery', () => {
    focusRows.current = [
      {
        kind: 'entity',
        id: 'focus-row',
        entity: {
          ...email('focus'),
          focus: {
            category: 'CUSTOMER',
            importance: 87,
            needsReply: true,
            needsFollowUp: false,
            importanceTrend: 'FLAT',
          },
        },
      } as EmailDataSourceItem,
    ];
    const { source, setState } = mount();
    expect(ids(source)).toEqual(['noise']);

    setState('tab', 'focus');
    expect(ids(source)).toEqual(['focus']);
    expect(source.hasMore()).toBe(false);
    const options = vi.mocked(useSoupItemsQuery).mock.calls[0][1];
    expect(options?.().enabled).toBe(false);

    setState('tab', 'noise');
    expect(ids(source)).toEqual(['noise']);
  });

  it('does not read disabled native data on the Reminders tab', () => {
    const { source, setState } = mount();
    expect(() => setState('tab', 'reminders')).not.toThrow();
    expect(ids(source)).toEqual([]);
    expect(vi.mocked(useSoupItemsQuery).mock.calls[0][1]?.().enabled).toBe(
      false
    );
    setState('tab', 'noise');
    expect(ids(source)).toEqual(['noise']);
  });

  it('drops a done row from Signal and Noise even when the page still lists it', () => {
    const { source, setState, setEntities } = mount();
    const archived = { ...email('archived'), done: true };
    const active = { ...email('active'), done: false };
    setEntities([archived, active]);
    expect(ids(source)).toEqual(['active']);
    setState('tab', 'important');
    expect(ids(source)).toEqual(['active']);
  });

  it('lists done rows on Archived and drops a row when it is unarchived', () => {
    const { source, setState, setEntities } = mount();
    const archived = { ...email('archived'), done: true };
    const active = { ...email('active'), done: false };
    batch(() => {
      setState('tab', 'archived');
      setEntities([archived, active]);
    });
    expect(ids(source)).toEqual(['archived']);
    expect(source.isLoading()).toBe(false);

    setEntities([{ ...archived, done: false }, active]);
    expect(ids(source)).toEqual([]);
    expect(source.isLoading()).toBe(false);
  });

  it('keeps a thread an Undo brings back when its Trash lands after the restore was requested', () => {
    const { source, setState, setEntities } = mount();
    const thread = email('thread');
    batch(() => {
      setState('tab', 'important');
      setEntities([thread]);
    });
    // The Undo came before the cache queued the Trash: the restore is
    // requested first, and the Trash's prediction lands after it.
    const restore = holdEmailRestore(
      emailFolderWrite(),
      ['thread'],
      ['thread']
    );
    try {
      setEntities([{ ...thread, done: true }]);
      expect(ids(source)).toEqual(['thread']);
      // The row reads as the Undo left it, to its actions and filters too.
      expect(doneFlags(source)).toEqual([false]);
      setState('facets', { done: ['not-done'] });
      expect(ids(source)).toEqual(['thread']);

      // Once the restore is answered, the record is current again.
      restore.settle(['thread']);
      expect(ids(source)).toEqual([]);
    } finally {
      restore.release();
    }
  });

  it('keeps a thread an Undo brings back in an inbox search while its Trash says it left', () => {
    const { source, setState, setSearchEntities } = mount('invoice');
    setState('searchScope', 'inbox');
    const restore = holdEmailRestore(
      emailFolderWrite(),
      ['thread'],
      ['thread']
    );
    try {
      setSearchEntities([{ ...email('thread'), done: true }]);
      expect(ids(source)).toEqual(['thread']);
    } finally {
      restore.release();
    }
    expect(ids(source)).toEqual([]);
  });

  it('keeps a thread an Undo returns to the archive on Archived', () => {
    const { source, setState, setEntities } = mount();
    const archived = { ...email('archived'), done: true };
    batch(() => {
      setState('tab', 'archived');
      setEntities([archived]);
    });
    const restore = holdEmailRestore(emailFolderWrite(), ['archived'], []);
    try {
      expect(ids(source)).toEqual(['archived']);
      expect(doneFlags(source)).toEqual([true]);
    } finally {
      restore.release();
    }
  });

  it('keeps search hits the service matched by attachment kind or invitation', () => {
    const { source, setState, setSearchEntities } = mount('invoice');
    batch(() => {
      setState('tab', 'all');
      setState('facets', {
        attachments: ['attachment-pdf'],
        calendar: ['has-calendar-invite'],
      });
      setSearchEntities([email('pdf-invite-hit')]);
    });
    expect(ids(source)).toEqual(['pdf-invite-hit']);
  });

  it('holds a search with ticked labels until it can name them', () => {
    const [fetched, setFetched] = createSignal(false);
    labelCatalog.fetched = fetched;
    labelCatalog.labels = () =>
      fetched() ? [{ id: 'larkspur', storedName: 'Customers/Larkspur' }] : [];
    try {
      const { source, setState } = mount('invoice');
      setState('facets', { labels: ['larkspur'] });
      const discovery = searchQueryMock.mock.results[0].value;
      expect(discovery.isEnabled).toBe(false);
      expect(ids(source)).toEqual([]);

      setFetched(true);
      expect(discovery.isEnabled).toBe(true);
      expect(
        searchQueryMock.mock.calls[0][0]().body.filters.email_filters
          .include_labels
      ).toEqual(['Customers/Larkspur']);
      expect(ids(source)).toEqual(['search']);
    } finally {
      labelCatalog.fetched = () => true;
      labelCatalog.labels = () => [];
    }
  });

  it('lists no hit when it can name none of the ticked labels', () => {
    const { source, setState } = mount('invoice');
    setState('facets', { labels: ['deleted-label'] });
    expect(searchQueryMock.mock.results[0].value.isEnabled).toBe(true);
    expect(ids(source)).toEqual([]);
  });

  it('still drops list rows without the selected attachment kind', () => {
    const { source, setState, setEntities } = mount();
    batch(() => {
      setState('tab', 'all');
      setState('facets', { attachments: ['attachment-pdf'] });
      setEntities([email('no-attachment')]);
    });
    expect(ids(source)).toEqual([]);
  });

  it('keeps Drafts search hits whose latest message is not the draft', () => {
    const { source, setState, setSearchEntities } = mount('invoice');
    const replyDraft = { ...email('reply-draft'), isDraft: false };
    batch(() => {
      setState('searchScope', 'drafts');
      setSearchEntities([replyDraft]);
    });
    expect(ids(source)).toEqual(['reply-draft']);
  });

  it('searches all mail from any tab, archived threads included', () => {
    const { source, setState, setSearchEntities } = mount('invoice');
    const archived = { ...email('archived'), done: true };
    const active = { ...email('active'), done: false };
    setSearchEntities([archived, active]);
    for (const tab of ['noise', 'important', 'sent', 'shared'] as const) {
      setState('tab', tab);
      expect(ids(source)).toEqual(['archived', 'active']);
    }
  });

  it('keeps only hits still in Focus for an in:focus search', () => {
    focusThreadIds.current = ['still-focus'];
    const { source, setState, setSearchEntities } = mount('invoice');
    setState('searchScope', 'focus');
    setSearchEntities([email('still-focus'), email('left-focus')]);
    expect(ids(source)).toEqual(['still-focus']);
    focusThreadIds.current = [];
  });

  it('sends the in: filter, not the tab, to the search service', () => {
    const { setState } = mount('invoice');
    setState('tab', 'important');
    const request = () =>
      searchQueryMock.mock.calls[0][0]().body.filters.email_filters;
    expect(request()).toEqual({ link_ids: ['inbox-a'] });

    setState('searchScope', 'sent');
    expect(request()).toEqual({ view: 'sent', link_ids: ['inbox-a'] });
    setState('searchScope', 'signal');
    expect(request()).toEqual({
      importance: true,
      shared: 'exclude',
      done: false,
      link_ids: ['inbox-a'],
    });
  });

  it('keeps only threads still in the inbox when an in: filter names an inbox view', () => {
    const { source, setState, setSearchEntities } = mount('invoice');
    const archived = { ...email('archived'), done: true };
    const active = { ...email('active'), done: false };
    setSearchEntities([archived, active]);
    for (const scope of ['inbox', 'signal', 'noise'] as const) {
      setState('searchScope', scope);
      expect(ids(source)).toEqual(['active']);
    }
  });

  it('searches all mail from Focus, Scheduled and Reminders instead of listing their own rows', () => {
    focusRows.current = [
      { kind: 'entity', id: 'focus-row', entity: email('focus') },
    ];
    scheduledRows.current = [
      { kind: 'entity', id: 'scheduled-row', entity: email('scheduled') },
    ];
    const { source, setState, setSearchEntities } = mount('invoice');
    setSearchEntities([email('hit')]);
    for (const tab of ['focus', 'scheduled', 'reminders'] as const) {
      setState('tab', tab);
      expect(ids(source)).toEqual(['hit']);
      expect(source.hasMore()).toBe(true);
    }
  });

  it('offers no inbox pages while the search text holds nothing the service can search for', async () => {
    const { source, query } = mount('"');
    expect(source.items()).toEqual([]);
    expect(source.hasMore()).toBe(false);
    expect(source.isLoading()).toBe(false);
    await source.loadMore();
    expect(query.fetchNextPage).not.toHaveBeenCalled();
  });

  it('pages past search hits the in: filter drops instead of offering Load More over no rows', async () => {
    const { source, setState, setSearchEntities, searchNext } =
      mount('invoice');
    searchNext.mockImplementationOnce(async () => {
      setSearchEntities([
        { ...email('active'), done: false },
        { ...email('archived'), done: true },
      ]);
    });
    batch(() => {
      setState('searchScope', 'archived');
      setSearchEntities([{ ...email('active'), done: false }]);
    });
    await vi.waitFor(() => expect(ids(source)).toEqual(['archived']));
    expect(searchNext).toHaveBeenCalledOnce();
  });

  it('pages past a search page the server filtered to nothing instead of reading as empty', async () => {
    const root = mount('invoice');
    const match = email('unread-match');
    root.setRetainedEntities([]);
    let seenEmptyAndIdle = false;
    const stopWatching = createRoot((stop) => {
      createEffect(() => {
        if (ids(root.source).length === 0 && !root.source.isLoading())
          seenEmptyAndIdle = true;
      });
      return stop;
    });
    let deliverNextPage = () => {};
    root.searchNext.mockImplementationOnce(
      () =>
        new Promise<void>((resolve) => {
          deliverNextPage = () => {
            batch(() => {
              root.setSearchEntities([match]);
              root.setRetainedEntities([match]);
              root.setSearchHasMore(false);
            });
            resolve();
          };
        })
    );
    try {
      batch(() => {
        root.setState('tab', 'all');
        root.setState('facets', { read: ['unread'] });
        root.setSearchEntities([]);
      });
      await vi.waitFor(() => expect(root.searchNext).toHaveBeenCalledOnce());
      expect(ids(root.source)).toEqual([]);
      expect(root.source.isLoading()).toBe(true);

      deliverNextPage();
      await vi.waitFor(() =>
        expect(ids(root.source)).toEqual(['unread-match'])
      );
    } finally {
      stopWatching();
    }
    expect(seenEmptyAndIdle).toBe(false);
    expect(root.source.isLoading()).toBe(false);
    expect(root.source.hasMore()).toBe(false);
  });

  it('reads on past list pages that hold no row instead of showing an empty list', async () => {
    const root = mount('');
    const labeled = email('labeled');
    root.setRetainedEntities([]);
    let seenEmptyAndIdle = false;
    const stopWatching = createRoot((stop) => {
      createEffect(() => {
        if (ids(root.source).length === 0 && !root.source.isLoading())
          seenEmptyAndIdle = true;
      });
      return stop;
    });
    // A label read that walked old mail answers with no row and a cursor,
    // twice, before a page finds one.
    let deliverRow = () => {};
    root.listNext
      .mockImplementationOnce(async () => {})
      .mockImplementationOnce(
        () =>
          new Promise<void>((resolve) => {
            deliverRow = () => {
              batch(() => {
                root.setDiscoveryEntities([labeled]);
                root.setListHasMore(false);
              });
              resolve();
            };
          })
      );
    try {
      batch(() => {
        root.setState('tab', 'all');
        root.setDiscoveryEntities([]);
      });
      await vi.waitFor(() => expect(root.listNext).toHaveBeenCalledTimes(2));
      expect(ids(root.source)).toEqual([]);
      expect(root.source.isLoading()).toBe(true);

      deliverRow();
      await vi.waitFor(() => expect(ids(root.source)).toEqual(['labeled']));
    } finally {
      stopWatching();
    }
    expect(seenEmptyAndIdle).toBe(false);
    expect(root.source.isLoading()).toBe(false);
    expect(root.source.hasMore()).toBe(false);
  });

  it('clears a failed read-on when the list is refreshed and reads on again', async () => {
    const root = mount('');
    root.setRetainedEntities([]);
    root.listNext
      .mockImplementationOnce(async () => {
        throw new Error('page failed');
      })
      .mockImplementationOnce(async () => {
        root.setListHasMore(false);
      });
    batch(() => {
      root.setState('tab', 'all');
      root.setDiscoveryEntities([]);
    });
    await vi.waitFor(() => expect(root.source.error()).toBeDefined());
    expect(root.listNext).toHaveBeenCalledOnce();

    await root.source.refresh();
    expect(root.source.error()).toBeUndefined();
    await vi.waitFor(() => expect(root.listNext).toHaveBeenCalledTimes(2));
    await vi.waitFor(() => expect(root.source.isLoading()).toBe(false));
    expect(root.source.error()).toBeUndefined();
    expect(root.source.hasMore()).toBe(false);
  });

  it('shows a list that reaches its end without a row as empty', async () => {
    const root = mount('');
    root.setRetainedEntities([]);
    root.listNext.mockImplementationOnce(async () => {
      root.setListHasMore(false);
    });
    batch(() => {
      root.setState('tab', 'all');
      root.setDiscoveryEntities([]);
    });
    await vi.waitFor(() => expect(root.listNext).toHaveBeenCalledOnce());
    await vi.waitFor(() => expect(root.source.isLoading()).toBe(false));
    expect(ids(root.source)).toEqual([]);
    expect(root.source.hasMore()).toBe(false);
  });

  it('trims in:archived search results to done threads', async () => {
    const { source, setState, setSearchEntities } = mount('invoice');
    const archived = { ...email('archived'), done: true };
    const active = { ...email('active'), done: false };
    batch(() => {
      setState('searchScope', 'archived');
      setSearchEntities([archived, active]);
    });
    expect(ids(source)).toEqual(['archived']);
    expect(source.isLoading()).toBe(false);

    setSearchEntities([{ ...archived, done: false }, active]);
    expect(ids(source)).toEqual([]);
    await vi.waitFor(() => expect(source.isLoading()).toBe(false));
    expect(source.hasMore()).toBe(false);
  });

  it('reads on after Load More through pages that keep no archived hit', async () => {
    const root = mount('invoice');
    const first = { ...email('first'), done: true };
    const later = { ...email('later'), done: true };
    batch(() => {
      root.setState('searchScope', 'archived');
      root.setSearchEntities([first]);
    });
    expect(ids(root.source)).toEqual(['first']);
    root.searchNext
      .mockImplementationOnce(async () => {})
      .mockImplementationOnce(async () => {})
      .mockImplementationOnce(async () => {
        root.setSearchEntities([first, later]);
      });

    await root.source.loadMore();
    await vi.waitFor(() =>
      expect(ids(root.source)).toEqual(['first', 'later'])
    );
    expect(root.searchNext).toHaveBeenCalledTimes(3);
    expect(root.source.items().at(-1)).toMatchObject({
      kind: 'load-more',
      isLoading: false,
    });
    expect(root.source.items().at(-1)).not.toHaveProperty('label');
  });

  it('stops a Load More after a bounded run of empty pages and says so', async () => {
    const root = mount('invoice');
    batch(() => {
      root.setState('searchScope', 'archived');
      root.setSearchEntities([{ ...email('first'), done: true }]);
    });
    root.searchNext.mockImplementation(async () => {});

    await root.source.loadMore();
    await vi.waitFor(() =>
      expect(root.source.items().at(-1)).toMatchObject({
        kind: 'load-more',
        label: EMPTY_PAGES_LOAD_MORE_LABEL,
      })
    );
    expect(root.searchNext).toHaveBeenCalledTimes(MAX_PAGES_PER_LOAD);
    expect(ids(root.source)).toEqual(['first']);
    expect(root.source.hasMore()).toBe(true);
  });

  it('does not suspend on pending native data while its fetch is paused', () => {
    const { source, setPaused, setEntities, query } = mount();
    expect(() => setPaused(true)).not.toThrow();
    expect(query.isLoading).toBe(false);
    expect(source.isLoading()).toBe(true);
    expect(ids(source)).toEqual([]);
    batch(() => {
      setEntities([email('resumed')]);
      setPaused(false);
    });
    expect(ids(source)).toEqual(['resumed']);
  });

  it('does not show Noise rows under other tabs while their cache reads are pending', () => {
    const { source, setState, setEntities, setLoading } = mount();
    expect(ids(source)).toEqual(['noise']);

    for (const tab of ['important', 'sent', 'all'] satisfies EmailTab[]) {
      batch(() => {
        setState('tab', tab);
        setLoading(true);
      });
      expect(ids(source)).toEqual([]);
      expect(source.isLoading()).toBe(true);
      expect(source.hasMore()).toBe(false);
      expect(source.items()).toEqual([]);
    }

    batch(() => {
      setEntities([email('all')]);
      setLoading(false);
    });
    expect(ids(source)).toEqual(['all']);
    expect(source.isLoading()).toBe(false);
    expect(source.hasMore()).toBe(true);
  });

  it('does not keep rows from the previous inbox while the new inbox loads', () => {
    const { source, setState, setLoading, setEntities, setListHasMore } =
      mount();
    expect(ids(source)).toEqual(['noise']);
    batch(() => {
      setState('inboxIds', ['inbox-b']);
      setLoading(true);
    });
    expect(ids(source)).toEqual([]);
    expect(source.isLoading()).toBe(true);
    // The new inbox has no mail at all.
    batch(() => {
      setEntities([]);
      setListHasMore(false);
      setLoading(false);
    });
    expect(ids(source)).toEqual([]);
    expect(source.isLoading()).toBe(false);
  });

  it('treats REST previous-query placeholders as loading, not current results', () => {
    const { source, setState, setPlaceholder } = mount();
    expect(ids(source)).toEqual(['noise']);
    batch(() => {
      setState('tab', 'sent');
      setPlaceholder(true);
    });
    expect(ids(source)).toEqual([]);
    expect(source.isLoading()).toBe(true);
    expect(source.hasMore()).toBe(false);
  });

  it('filters discovery before pagination while retaining a newly read row across refresh', () => {
    const {
      source,
      setState,
      setEntities,
      setDiscoveryEntities,
      setRetainedEntities,
    } = mount();
    batch(() => {
      setState('facets', { read: ['unread'], done: ['not-done'] });
      setEntities([
        email('before'),
        email('focused'),
        { ...email('already-read'), isRead: true },
        email('after'),
      ]);
    });
    expect(ids(source)).toEqual(['before', 'focused', 'after']);

    const queryArgs = vi.mocked(useSoupItemsQuery).mock.calls[0][0];
    expect(queryArgs()).toEqual(
      buildEmailSoupInput({
        tab: 'noise',
        inboxIds: ['inbox-a'],
        facets: { read: ['unread'], done: ['not-done'] },
        facetContext: { tagPropertyDefinitionByOptionId: new Map() },
      })
    );

    // Both the optimistic response and the subsequent full server page keep
    // the newly read row, in place, without admitting previously read mail.
    const refreshed = [
      email('before'),
      { ...email('focused'), isRead: true },
      { ...email('already-read'), isRead: true },
      email('after'),
    ];
    setEntities(refreshed);
    expect(ids(source)).toEqual(['before', 'focused', 'after']);
    setDiscoveryEntities(refreshed.filter((entity) => !entity.isRead));
    expect(ids(source)).toEqual(['before', 'focused', 'after']);
    const lookups = vi.mocked(useSoupItemsQuery).mock.calls.slice(1);
    expect(lookups.length).toBeGreaterThan(0);
    expect(JSON.stringify(lookups[0][0]()?.filters?.emailFilter)).not.toContain(
      '"read"'
    );
    expect(JSON.stringify(lookups[0][0]()?.filters?.emailFilter)).toContain(
      'focused'
    );

    // Confirmed archive/trash exclusion drops the row, despite its snapshot.
    setRetainedEntities(refreshed.filter((entity) => entity.id !== 'focused'));
    expect(ids(source)).toEqual(['before', 'after']);
  });

  it('discovers unread mail after 100 read threads and paginates only unread discovery', async () => {
    const { source, query, setState, setEntities } = mount();
    setEntities([]);
    setState('facets', { read: ['unread'] });
    const mailbox = [
      ...Array.from({ length: 100 }, (_, index) => ({
        ...email(`read-${index}`),
        isRead: true,
      })),
      ...Array.from({ length: 205 }, (_, index) => email(`unread-${index}`)),
    ];
    const args = vi.mocked(useSoupItemsQuery).mock.calls[0][0];
    // A server fixture applies the transmitted predicate before its page limit.
    const matching = JSON.stringify(args()?.filters?.emailFilter).includes(
      '"read":false'
    )
      ? mailbox.filter((email) => !email.isRead)
      : mailbox;
    setEntities(matching.slice(0, 100));
    expect(ids(source)).toEqual(
      matching.slice(0, 100).map((email) => email.id)
    );
    expect(ids(source)[0]).toBe('unread-0');
    vi.mocked(query.fetchNextPage).mockImplementation(async () => {
      setEntities(matching);
    });
    // The empty list above already read on once; Load More reads one page.
    const fetchedBefore = vi.mocked(query.fetchNextPage).mock.calls.length;
    await source.loadMore();
    expect(ids(source)).toHaveLength(205);
    expect(vi.mocked(query.fetchNextPage).mock.calls.length).toBe(
      fetchedBefore + 1
    );
    const lookupArgs = vi
      .mocked(useSoupItemsQuery)
      .mock.calls.slice(1)
      .map(([args]) => args());
    expect(lookupArgs).toHaveLength(3);
    expect(lookupArgs.every((args) => args?.limit === 100)).toBe(true);
    expect(
      lookupArgs.map(
        (args) =>
          (
            JSON.stringify(args?.filters?.emailFilter).match(/"threadId"/g) ??
            []
          ).length
      )
    ).toEqual([100, 100, 5]);
  });

  it('retains read search hits through a filtered search refresh using ID-scoped readless lookups', async () => {
    const {
      source,
      setState,
      setSearchDiscoveryEntities,
      setRetainedSearchEntities,
      searchRefetch,
      retainedSearchRefetch,
    } = mount('invoice');
    setState('facets', { read: ['unread'] });
    expect(ids(source)).toEqual(['search']);
    batch(() => {
      setSearchDiscoveryEntities([]);
      setRetainedSearchEntities([{ ...email('search'), isRead: true }]);
    });
    await source.refresh();
    expect(ids(source)).toEqual(['search']);
    expect(source.items().find((row) => row.kind === 'entity')).toMatchObject({
      entity: { isRead: true },
    });
    expect(searchRefetch).toHaveBeenCalledOnce();
    expect(retainedSearchRefetch).toHaveBeenCalledOnce();
    const discovery = searchQueryMock.mock.calls[0][0]();
    const retained = searchQueryMock.mock.calls.at(-1)![0]();
    expect(discovery.body.filters.email_filters.is_read).toBe(false);
    expect(retained.body.filters.email_filters).toEqual({
      email_thread_ids: ['search'],
      link_ids: ['inbox-a'],
    });
    expect(retained.body.filters.email_filters.is_read).toBeUndefined();
    expect(retained.body.query).toBe('invoice');
    setRetainedSearchEntities([]);
    expect(ids(source)).toEqual([]);
  });

  it('bridges pending retained reads without suspending, then honors authoritative exclusions', () => {
    const {
      source,
      setState,
      setDiscoveryEntities,
      setRetainedEntities,
      setRetentionLoading,
    } = mount();
    batch(() => {
      setState('facets', { read: ['unread'] });
      setRetentionLoading(true);
    });
    expect(ids(source)).toEqual(['noise']);
    setDiscoveryEntities([]);
    expect(ids(source)).toEqual(['noise']);
    batch(() => {
      setRetainedEntities([]);
      setRetentionLoading(false);
    });
    expect(ids(source)).toEqual([]);
    setRetentionLoading(true);
    expect(ids(source)).toEqual([]);
  });

  it('keeps the confirmed read flag while a retained batch reloads', () => {
    const {
      source,
      setState,
      setDiscoveryEntities,
      setRetainedEntities,
      setRetentionLoading,
    } = mount();
    setState('facets', { read: ['unread'] });
    expect(ids(source)).toEqual(['noise']);
    batch(() => {
      setDiscoveryEntities([]);
      setRetainedEntities([{ ...email('noise'), isRead: true }]);
    });
    expect(source.items().find((row) => row.kind === 'entity')).toMatchObject({
      entity: { isRead: true },
    });
    setRetentionLoading(true);
    expect(source.items().find((row) => row.kind === 'entity')).toMatchObject({
      entity: { isRead: true },
    });
  });

  it('does not retain admitted hits when the search text changes', () => {
    const {
      source,
      setState,
      setSearchDiscoveryEntities,
      setRetainedSearchEntities,
    } = mount('invoice');
    setState('facets', { read: ['unread'] });
    expect(ids(source)).toEqual(['search']);
    batch(() => {
      setSearchDiscoveryEntities([]);
      setRetainedSearchEntities([{ ...email('search'), isRead: true }]);
    });
    expect(ids(source)).toEqual(['search']);
    setState('search', 'different');
    expect(ids(source)).toEqual([]);
  });

  it('resets read admission when the read filter changes', () => {
    const { source, setState, setEntities } = mount();
    setState('facets', { read: ['unread'] });
    expect(ids(source)).toEqual(['noise']);
    setEntities([{ ...email('noise'), isRead: true }]);
    expect(ids(source)).toEqual(['noise']);
    setState('facets', { read: ['read'] });
    expect(ids(source)).toEqual(['noise']);
    setState('facets', { read: ['unread'] });
    expect(ids(source)).toEqual([]);
  });

  it('keeps current-query cached results visible during a background refresh', () => {
    const { source, setFetching } = mount();
    setFetching(true);
    expect(ids(source)).toEqual(['noise']);
    expect(source.isLoading()).toBe(false);
    expect(source.isFetching()).toBe(true);
  });

  it('clears retained active-search rows and reports loading while tag sets are pending', () => {
    const {
      source,
      setState,
      setTagSetsReady,
      searchEntities,
      setSearchEntities,
    } = mount('invoice');
    expect(ids(source)).toEqual(['search']);
    expect(source.isLoading()).toBe(false);
    expect(source.hasMore()).toBe(true);

    batch(() => {
      setState('facets', { tags: ['pending-tag'] });
      setTagSetsReady(false);
    });
    // The shared search still holds the previous service result.
    expect(searchEntities().map((entity) => entity.id)).toEqual(['search']);
    expect(ids(source)).toEqual([]);
    expect(source.items()).toEqual([]);
    expect(source.isLoading()).toBe(true);
    expect(source.hasMore()).toBe(false);

    batch(() => {
      setSearchEntities([email('refined-search')]);
      setTagSetsReady(true);
    });
    expect(ids(source)).toEqual(['refined-search']);
    expect(source.isLoading()).toBe(false);
  });

  it('does not retain unfiltered rows while a tag selection waits for tag sets', () => {
    const { source, setState, setTagSetsReady } = mount();
    expect(ids(source)).toEqual(['noise']);
    batch(() => {
      setState('facets', { tags: ['pending-tag'] });
      setTagSetsReady(false);
    });
    expect(ids(source)).toEqual([]);
    expect(source.isLoading()).toBe(true);
    expect(source.hasMore()).toBe(false);
  });
});

vi.mock('./use-reminder-email-source', () => ({
  useReminderEmailSource: () => ({
    items: () => [],
    isLoading: () => false,
    isFetching: () => false,
    error: () => undefined,
    hasMore: () => false,
    isLoadingMore: () => false,
    loadMore: async () => {},
    refresh: async () => {},
  }),
}));

it('recovers a first-use draft before remote discovery and preserves mailbox/search scope', () => {
  const [copies, setCopies] = createSignal<LocalDraft[]>([
    {
      key: 'local-draft',
      draftId: 'local-draft',
      threadId: 'local-thread',
      accountId: 'alice',
      generation: 'generation',
      revision: 1,
      acknowledgedRevision: 0,
      content: { subject: 'Offline receipt' },
      attachments: [],
      status: 'dirty',
      updatedAt: 1,
    },
  ]);
  localDrafts.read = copies;
  const state = mount();
  state.setState({ tab: 'drafts', inboxIds: undefined });
  state.setLoading(true);
  expect(ids(state.source)).toEqual(['local-thread']);
  expect(state.source.isLoading()).toBe(false);
  state.setState('inboxIds', ['inbox-a']);
  expect(ids(state.source)).toEqual([]);
  setCopies([
    { ...copies()[0], inboxId: 'inbox-a', senderEmail: 'alias@example.com' },
  ]);
  expect(ids(state.source)).toEqual(['local-thread']);
  state.setState('aliasFilter', {
    inboxId: 'inbox-a',
    emailAddress: 'another@example.com',
  });
  expect(ids(state.source)).toEqual([]);
  state.setState('aliasFilter', undefined);
  state.setState('search', 'receipt');
  expect(ids(state.source)).toContain('local-thread');
  state.setState('search', 'unrelated');
  expect(ids(state.source)).not.toContain('local-thread');
  state.setState({ search: '', facets: { read: ['unread'] } });
  expect(ids(state.source)).toEqual([]);
  state.setState({ facets: {}, tab: 'sent' });
  expect(ids(state.source)).toEqual([]);
  state.setState('tab', 'drafts');
  state.setLoading(false);
  state.setEntities([{ ...email('local-thread'), isDraft: true }]);
  expect(ids(state.source)).toEqual(['local-thread']);
  expect(
    state.source.items().find((row) => row.kind === 'entity')?.entity.name
  ).toBe('Offline receipt');
  setCopies([{ ...copies()[0], status: 'synced', acknowledgedRevision: 1 }]);
  expect(ids(state.source)).toEqual(['local-thread']);
});

it('keeps confirmed thread flags when a local reply supplies newer draft text', () => {
  localDrafts.read = () => [
    {
      key: 'reply',
      draftId: 'reply',
      threadId: 'thread',
      accountId: 'alice',
      inboxId: 'inbox-a',
      generation: 'generation',
      revision: 1,
      acknowledgedRevision: 0,
      content: { subject: 'Local reply' },
      attachments: [],
      status: 'dirty',
      updatedAt: 1,
    },
  ];
  const state = mount();
  state.setState('tab', 'drafts');
  state.setEntities([
    {
      ...email('thread'),
      isDraft: true,
      isRead: false,
      done: true,
      isImportant: true,
      isSignal: false,
    },
  ]);
  state.setState('facets', { read: ['unread'], done: ['done'] });
  expect(ids(state.source)).toEqual(['thread']);
  expect(
    state.source.items().find((row) => row.kind === 'entity')?.entity
  ).toMatchObject({
    name: 'Local reply',
    isRead: false,
    done: true,
    isImportant: true,
    isSignal: false,
  });
});

it('does not resurrect a filtered thread with synthetic local draft flags', () => {
  localDrafts.read = () => [
    {
      key: 'reply',
      draftId: 'reply',
      threadId: 'thread',
      accountId: 'alice',
      inboxId: 'inbox-a',
      generation: 'generation',
      revision: 1,
      acknowledgedRevision: 0,
      content: { subject: 'Local reply' },
      attachments: [],
      status: 'dirty',
      updatedAt: 1,
    },
  ];
  const state = mount();
  state.setState({ tab: 'drafts', facets: { done: ['not-done'] } });
  state.setDiscoveryEntities([]);
  state.setRetainedEntities([
    { ...email('thread'), isDraft: true, done: true },
  ]);
  expect(ids(state.source)).toEqual([]);
  state.setState('facets', { done: ['done'] });
  expect(ids(state.source)).toEqual(['thread']);
});

it('retains a remote body-search match when its local draft subject does not match', () => {
  localDrafts.read = () => [
    {
      key: 'reply',
      draftId: 'reply',
      threadId: 'thread',
      accountId: 'alice',
      inboxId: 'inbox-a',
      generation: 'generation',
      revision: 1,
      acknowledgedRevision: 0,
      content: { subject: 'Weekly update' },
      attachments: [],
      status: 'dirty',
      updatedAt: 1,
    },
  ];
  const state = mount('invoice');
  state.setState('tab', 'all');
  state.setSearchEntities([
    {
      ...email('thread'),
      name: 'Weekly update',
      snippet: 'Your invoice is attached',
    },
  ]);
  expect(ids(state.source)).toEqual(['thread']);
  expect(
    state.source.items().find((row) => row.kind === 'entity')?.entity
  ).toMatchObject({
    snippet: 'Your invoice is attached',
  });
});
