import { analytics } from '@app/lib/analytics';
import { arrayEquals } from '@core/util/compareUtils';
import { debouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  memberAddressMatch,
  type OutsideMember,
  otherMemberAddresses,
  outsideMemberMatch,
} from '@core/util/member-address-match';
import { type EntityData, isChannelEntity } from '@entity/types/entity';
import { isSearchEntity, type WithSearch } from '@entity/types/search';
import {
  type SearchSoupQueryArgs,
  useSearchSoupQuery,
  validateSearchServiceText,
} from '@queries/soup/search';
import { straightenQuotes } from '@queries/soup/search-quotes';
import { ReactiveMap } from '@solid-primitives/map';
import { createLazyMemo } from '@solid-primitives/memo';
import { ResultAsync } from 'neverthrow';
import {
  type Accessor,
  batch,
  createEffect,
  createMemo,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import type { SoupSearchPoolEntry } from './context';
import { SERVICE_SEARCH_DEBOUNCE_MS } from './service-debounce';
import {
  type ChannelMembers,
  createSoupFreshSearch,
  nameFuzzySearchFilter,
  orderByNameMatch,
  shownMatchedMember,
  showsMatchedMember,
} from './utils';

const LOCAL_SEARCH_DEBOUNCE_MS = 20;
const FEATURED_RESULT_COUNT = 3;
/**
 * The most channels a search lists by name: one page, the search service's
 * page size. One letter can name thousands of a member's channels; the
 * service's pages list the rest.
 */
const LOCAL_CHANNEL_MATCH_LIMIT = 100;
/** A query whose results stay unreplaced this long counts as one search. */
const SEARCH_SETTLE_MS = 1500;

export type SoupSearchMatchType = 'exact' | 'partial';

export type SoupSearchRequest = {
  query: string;
  matchType: SoupSearchMatchType;
};

export type CreateSearchStateOptions = {
  /** Where the search runs (a view id such as 'search' or 'email'), for analytics. */
  surface: Accessor<string>;
  text: Accessor<string>;
  /**
   * The words names are matched with, when they differ from `text`: a query's
   * operators are not part of any name.
   */
  nameText?: Accessor<string>;
  buildRequest: (search: SoupSearchRequest) => SearchSoupQueryArgs;
  enabled?: Accessor<boolean>;
  localPool?: Accessor<SoupSearchPoolEntry[]>;
  disableLocalSearch?: Accessor<boolean>;
  hideLocalResults?: Accessor<boolean>;
  searchPaused?: Accessor<boolean>;
  /**
   * Keeps the last search's service results while the next one waits or
   * loads, so the list doesn't drop to the few name matches, or to nothing,
   * for a moment that reads as a final answer.
   */
  keepRowsWhileSearching?: Accessor<boolean>;
  /** The viewer, whose own address finds no channel: a word holding `@`
   * finds one by another member's. */
  viewerId?: Accessor<string | undefined>;
  /** Match each typed word in the local pool only whole or as a run from a
   * word's start (`createSoupFreshSearch`). */
  unbrokenTermsOnly?: Accessor<boolean>;
  /** The outside members the device holds for channels, by id, or
   * undefined while it has no cache to read. A service result lists none,
   * and the local pool only those of the channels in it, so without this a
   * channel found by its customer's name shows no one. */
  readChannelOutsideMembers?: (
    channelIds: readonly string[]
  ) => Promise<ReadonlyMap<string, readonly OutsideMember[]> | undefined>;
};

/**
 * The ranked matches with at most {@link LOCAL_CHANNEL_MATCH_LIMIT} channels,
 * in the ranking's order. The ranking orders name matches by kind and
 * recency, not by how well they match, so the channels kept are those Search
 * would rank first among its best matches.
 */
function withChannelLimit<T extends { item: SoupSearchPoolEntry }>(
  ranked: T[],
  text: string
): T[] {
  const channels = ranked.filter(({ item }) => item.data.type === 'channel');
  if (channels.length <= LOCAL_CHANNEL_MATCH_LIMIT) return ranked;

  const kept = new Set(
    orderByNameMatch(channels, ({ item }) => item.data, text).slice(
      0,
      LOCAL_CHANNEL_MATCH_LIMIT
    )
  );
  return ranked.filter(
    (result) => result.item.data.type !== 'channel' || kept.has(result)
  );
}

export function soupSearchMatchType(query: string): SoupSearchMatchType {
  const trimmed = straightenQuotes(query).trim();
  const quoted =
    trimmed.length >= 2 &&
    trimmed.startsWith('"') &&
    trimmed.endsWith('"') &&
    trimmed.indexOf('"', 1) === trimmed.length - 1;

  return quoted ? 'exact' : 'partial';
}

/** Coarse result-count buckets; the first page caps the count. */
function searchResultCountBucket(count: number): string {
  if (count === 0) return '0';
  if (count < 10) return '1-9';
  if (count < 50) return '10-49';
  return '50+';
}

/**
 * Reports one `search_performed` per settled service query. Results landing
 * for a newer query replace the pending report, so typing reports only the
 * query the user stopped on; leaving the surface reports it at once. Once
 * service search turns off (the box is cleared), the same query counts again.
 */
function trackSettledSearches(
  surface: Accessor<string>,
  searching: Accessor<boolean>,
  landed: Accessor<
    { query: string; matchType: SoupSearchMatchType; count: number } | undefined
  >
) {
  // Refetches and later pages of the same query are not new searches.
  let lastQuery: string | undefined;
  let pending: (() => void) | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const flush = () => {
    clearTimeout(timer);
    pending?.();
    pending = undefined;
  };
  createEffect(() => {
    if (!searching()) {
      lastQuery = undefined;
      return;
    }
    const search = landed();
    if (!search || search.query === lastQuery) return;
    lastQuery = search.query;
    clearTimeout(timer);
    const properties = {
      surface: untrack(surface),
      matchType: search.matchType,
      resultCount: searchResultCountBucket(search.count),
    };
    pending = () => analytics.track('search_performed', properties);
    timer = setTimeout(flush, SEARCH_SETTLE_MS);
  });
  onCleanup(flush);
}

/**
 * Combines local quick-access search with service-backed results while
 * retaining the established Soup search behavior.
 */
export function createSearchState(options: CreateSearchStateOptions) {
  const text = createMemo(() => options.text().trim());
  const nameText = createMemo(() =>
    (options.nameText ?? options.text)().trim()
  );
  const localText = debouncedDependent(nameText, LOCAL_SEARCH_DEBOUNCE_MS);
  const serviceText = debouncedDependent(text, SERVICE_SEARCH_DEBOUNCE_MS);

  const isSearching = () => text().length > 0;
  const isServiceDebounceSettled = () => text() === serviceText();
  const isServiceDisabled = () => !validateSearchServiceText(serviceText());

  const queryEnabled = () =>
    !isServiceDisabled() &&
    isServiceDebounceSettled() &&
    !options.searchPaused?.() &&
    (options.enabled?.() ?? true);

  const searchQuery = useSearchSoupQuery(
    () =>
      options.buildRequest({
        query: serviceText(),
        matchType: soupSearchMatchType(serviceText()),
      }),
    () => ({ enabled: queryEnabled() })
  );

  const localPool = () => options.localPool?.() ?? [];

  const localRanking = createMemo(() => {
    const query = localText();
    if (options.disableLocalSearch?.() || !query) return [];
    return createSoupFreshSearch(options.viewerId?.(), {
      unbrokenTermsOnly: options.unbrokenTermsOnly?.() ?? false,
    })(localPool(), query);
  });

  const localChannelMatchIds = createMemo(
    () =>
      options.hideLocalResults?.()
        ? []
        : localRanking().flatMap(({ item }) =>
            item.data.type === 'channel' ? [item.data.id] : []
          ),
    [],
    { equals: arrayEquals }
  );

  const localFuzzyPoolResults = createMemo((): WithSearch<EntityData>[] => {
    const query = localText();
    if (options.disableLocalSearch?.() || !query) return [];
    const viewerId = options.viewerId?.();
    const ranked = withChannelLimit(localRanking(), query);
    const entities = ranked.map((result) => result.item.data);
    const named = new Map(
      nameFuzzySearchFilter(entities, query).map((entity) => [
        entity.id,
        entity,
      ])
    );
    const unbrokenRuns = options.unbrokenTermsOnly?.() ?? false;
    // A channel a member's address or an outside member found holds none of
    // the typed letters the name matcher looks for.
    return ranked.flatMap(({ item }): WithSearch<EntityData>[] => {
      const entity = named.get(item.data.id);
      if (entity) return [entity as WithSearch<EntityData>];
      const { data } = item;
      const byMember =
        data.type === 'channel' &&
        (memberAddressMatch(
          data.name,
          otherMemberAddresses(data.participantIds, viewerId),
          query
        ) !== undefined ||
          (!!data.outsideMembers &&
            outsideMemberMatch(data.name, data.outsideMembers, query, {
              unbrokenRuns,
            }) !== undefined));
      return byMember ? nameFuzzySearchFilter([data], '') : [];
    });
  });

  // A service result has no members of its own beyond its participants: the
  // pool's row for the same channel may list its outside members. Built once
  // per pool, not per keystroke, and only once a channel result asks.
  const poolMembers = createLazyMemo(
    () =>
      new Map(
        localPool().flatMap(({ data }) =>
          data.type === 'channel'
            ? [
                [
                  data.id,
                  {
                    participantIds: data.participantIds,
                    outsideMembers: data.outsideMembers,
                  } satisfies ChannelMembers,
                ] as const,
              ]
            : []
        )
      )
  );
  // The outside members read for service results the pool doesn't list,
  // each channel once per search state. A failed read, or one before the
  // device has a cache, asks again when the results next change.
  const readMembers = new ReactiveMap<string, readonly OutsideMember[]>();
  const askedMembers = new Set<string>();
  const readMembersOf = async (
    read: NonNullable<CreateSearchStateOptions['readChannelOutsideMembers']>,
    channelIds: readonly string[]
  ) => {
    const result = await ResultAsync.fromPromise(
      read(channelIds),
      (error) => error
    );
    const answer = result.isOk() ? result.value : undefined;
    if (!answer) {
      for (const id of channelIds) askedMembers.delete(id);
      // fireAndForget reports it, cache navigations aside.
      if (result.isErr()) throw result.error;
      return;
    }
    batch(() => {
      for (const [id, members] of answer) readMembers.set(id, members);
    });
  };
  // A service result keeps its object while the member shown beside it
  // stays, so its row isn't redrawn on every keystroke. Local rows are new
  // objects on every keystroke anyway.
  const shownMembers = new WeakMap<
    EntityData,
    { member: string; entity: EntityData }
  >();
  const withMatchedMembers = <T extends EntityData>(entities: T[]): T[] => {
    const query = localText();
    if (!query) return entities;
    const viewerId = options.viewerId?.();
    let annotatedAny = false;
    const annotatedRows = entities.map((entity) => {
      if (entity.type !== 'channel') return entity;
      const pooled = poolMembers().get(entity.id);
      const member = shownMatchedMember(
        entity,
        {
          participantIds: entity.participantIds ?? pooled?.participantIds,
          outsideMembers:
            entity.outsideMembers ??
            pooled?.outsideMembers ??
            readMembers.get(entity.id),
        },
        viewerId,
        query
      );
      if (!member) return entity;
      annotatedAny = true;
      const shown = shownMembers.get(entity);
      if (shown?.member === member) return shown.entity as T;
      const search = isSearchEntity(entity)
        ? entity.search
        : nameFuzzySearchFilter([entity], '')[0].search;
      const annotated = {
        ...entity,
        search: { ...search, matchedMember: member },
      };
      shownMembers.set(entity, { member, entity: annotated });
      return annotated;
    });
    return annotatedAny ? annotatedRows : entities;
  };

  const localFuzzyResults = createMemo(() => {
    if (options.hideLocalResults?.()) return [];

    const entities = localFuzzyPoolResults();
    const channels = entities.filter((entity) => isChannelEntity(entity));

    const nonChannels = entities
      .filter((entity) => !isChannelEntity(entity))
      .slice(0, FEATURED_RESULT_COUNT);

    return withMatchedMembers([...channels, ...nonChannels]);
  });

  const serviceRows = createMemo<EntityData[]>((previous) => {
    // A cleared field drops what it kept, even while the debounce still
    // holds the old query.
    if (!isSearching() || isServiceDisabled()) return [];

    if (options.keepRowsWhileSearching?.()) {
      // Until the next search has rows of its own, the last ones stay; rows
      // it already has stay through a refetch, and through one that fails.
      const waiting =
        !isServiceDebounceSettled() ||
        searchQuery.isPending ||
        searchQuery.isPlaceholderData;
      return waiting ? previous : (searchQuery.data ?? []);
    }

    if (
      !isServiceDebounceSettled() ||
      !searchQuery.isSuccess ||
      searchQuery.isPlaceholderData
    )
      return [];

    if (searchQuery.isFetching && !searchQuery.isFetchingNextPage) return [];

    return searchQuery.data ?? [];
  }, []);
  const unlistedServiceChannelIds = createMemo(
    () =>
      serviceRows().flatMap((entity) =>
        entity.type === 'channel' &&
        showsMatchedMember(entity) &&
        !entity.outsideMembers &&
        !poolMembers().get(entity.id)?.outsideMembers
          ? [entity.id]
          : []
      ),
    [],
    { equals: arrayEquals }
  );
  createEffect(
    on(unlistedServiceChannelIds, (channelIds) => {
      const read = options.readChannelOutsideMembers;
      if (!read) return;
      const unasked = channelIds.filter((id) => !askedMembers.has(id));
      if (unasked.length === 0) return;
      for (const id of unasked) askedMembers.add(id);
      fireAndForget(readMembersOf(read, unasked), 'soup-search');
    })
  );
  const serviceSearchResults = createMemo(() =>
    withMatchedMembers(serviceRows())
  );

  trackSettledSearches(options.surface, queryEnabled, () => {
    const query = serviceText();
    if (
      !searchQuery.isSuccess ||
      searchQuery.isPlaceholderData ||
      searchQuery.isFetching
    )
      return undefined;
    return {
      query,
      matchType: soupSearchMatchType(query),
      count: searchQuery.data?.length ?? 0,
    };
  });

  const featuredIds = createMemo<string[]>(
    () => localFuzzyResults().map((entity) => entity.id),
    [],
    { equals: arrayEquals }
  );

  const data = createMemo<EntityData[]>((previous) => {
    if (!isSearching()) return [];

    const local = localFuzzyResults();
    const service = serviceSearchResults();
    const merged = [...service, ...local];

    if (
      merged.length === 0 &&
      previous.length > 0 &&
      nameText() !== localText()
    ) {
      return previous;
    }

    const byId = new Map<string, EntityData>();

    for (const entity of merged) {
      if (!byId.has(entity.id)) byId.set(entity.id, entity);
    }

    const featured = new Set(featuredIds());

    return [
      ...featuredIds().flatMap((id) => {
        const entity = byId.get(id);
        return entity ? [entity] : [];
      }),
      ...[...byId.values()].filter((entity) => !featured.has(entity.id)),
    ];
  }, []);

  const isLocalSearchSettling = () =>
    isSearching() && nameText() !== localText();

  const isSearchServiceLoading = () => {
    if (!isSearching() || !validateSearchServiceText(text())) return false;

    if (!(options.enabled?.() ?? true) || options.searchPaused?.())
      return false;

    if (!isServiceDebounceSettled()) return true;

    return searchQuery.isFetching && !searchQuery.isFetchingNextPage;
  };

  return {
    data,
    isSearching,
    localFuzzyResults,
    /**
     * Every channel the local search matched by name, the ones past
     * {@link LOCAL_CHANNEL_MATCH_LIMIT} that it doesn't list included.
     */
    localChannelMatchIds,
    /** The trimmed text the local name matches were found with. */
    localSearchText: localText,
    serviceSearchResults,
    featuredIds,
    searchQuery,
    isSearchServiceLoading,
    isLocalSearchSettling,
    /** The service's text has caught up with the typed text. */
    isServiceDebounceSettled,
    isSettling: () => isLocalSearchSettling() || isSearchServiceLoading(),
    usesServiceSearch: queryEnabled,
    isLoading: () => isSearchServiceLoading() && data().length === 0,
    isFetching: () =>
      isSearchServiceLoading() || (queryEnabled() && searchQuery.isFetching),
    error: () =>
      searchQuery.error instanceof Error ? searchQuery.error : undefined,
    hasNextPage: () =>
      queryEnabled() &&
      !searchQuery.isPlaceholderData &&
      (searchQuery.hasNextPage ?? false),
    isFetchingNextPage: () => queryEnabled() && searchQuery.isFetchingNextPage,
    fetchNextPage: () => searchQuery.fetchNextPage(),
    refetch: () => searchQuery.refetch(),
    /** Refetches the service results, throwing on failure so a caller (mobile
     * pull-to-refresh) can report the outcome. Resolves without a request
     * when the service query is disabled — a short or paused query renders
     * local fuzzy matches, which have no network source to refetch. */
    refresh: async () => {
      if (!searchQuery.isEnabled) return;
      await searchQuery.refetch({ throwOnError: true });
    },
  };
}

export type SearchState = ReturnType<typeof createSearchState>;
