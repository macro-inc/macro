import { useCrmContactDiscovery } from '@app/features/crm/record-adapter';
import { EMAIL_TAB_LABELS } from '@app/features/email-view/constants';
import {
  type SearchOperatorLookup,
  searchOperatorKnownNames,
} from '@app/features/next-soup/core/search-operator-filters';
import {
  SEARCH_OPERATOR_TYPES,
  type SearchQueryParts,
  searchOperatorIndexes,
  searchQueryParts,
} from '@app/features/next-soup/core/search-operators';
import { createTagOptions } from '@app/features/next-soup/soup-view/filters-bar/tag-filter-state';
import {
  apartSearchMessage,
  createSearchEmptyReading,
  unmatchedSearchMessage,
  useOpenMailFolder,
} from '@app/features/next-soup/soup-view/search-empty-reading';
import { createSearchOperatorLookup } from '@app/features/next-soup/soup-view/search-operator-lookup';
import { searchWaitMessage } from '@app/features/next-soup/soup-view/search-wait-message';
import { SoupListSkeleton } from '@app/features/next-soup/soup-view/soup-list-skeleton';
import { openEntityInSplitFromUnifiedList } from '@app/features/next-soup/utils';
import { projectRouteId } from '@app/features/projects/core/route';
import { createSoupRowStore } from '@app/features/soup/collection/row-store';
import { useOptionalSearchContext } from '@app/features/soup/search';
import { searchMemberSources } from '@app/features/soup/search/channel-members';
import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { MobileTopEdgeFade } from '@components/app/mobile/MobileEdgeFade';
import { MobileViewsRow } from '@components/app/mobile/MobileViewsRow';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { toast } from '@core/component/Toast/Toast';
import type { Bucket, QuickAccessItem } from '@core/context/quickAccess';
import { useIsAuthenticated, useUserId } from '@core/context/user';
import { deepEqual } from '@core/util/compareUtils';
import { debouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { useOpenDirectMessage } from '@core/util/open-direct-message';
import { isTransientRequestError } from '@core/util/request-error';
import {
  type EntityData,
  ListEntity,
  ListEntityMetadataQueryProvider,
  ListLayoutProvider,
  type SearchLocation,
} from '@entity';
import { Telemetry } from '@macro-inc/observability';
import { useDatabaseDiscoverySync } from '@queries/storage/databases';
import { Button, CommandMenuListItem, Skeleton, type SkeletonWidth } from '@ui';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  For,
  Match,
  on,
  Show,
  Suspense,
  Switch,
  untrack,
} from 'solid-js';
import { type VirtualizerHandle, VList } from 'virtua/solid';
import { useUniversalInputEnabled } from '../../universal-input/use-universal-input';
import { ItemDisplay } from '../CommandItem';
import {
  searchIndexAlsoLists,
  searchIndexCategory,
  searchIndexLeavesOut,
} from '../category-search-filters';
import { commandSearchResultKey } from '../contact-items';
import { channelNameQuery } from '../core/channel-name-query';
import {
  type EntitySearchCategory,
  useEntitySearch,
} from '../queries/entity-search';
import {
  createMobileCategoryFullTextSearch,
  createMobileFullTextSearch,
} from '../queries/mobile-full-text-search';
import { useCommandServiceSearch } from '../queries/service-search';
import { sameRankInput } from '../rank-command-search-items';
import { createSearchingLine } from '../views/searching-line';
import { createMobileSearchEntry } from './create-mobile-search-entry';
import { createSearchPagination } from './create-search-pagination';
import { createSearchResultWindow } from './create-search-result-window';
import { createSearchRowItem, createSearchRows } from './create-search-rows';
import { createSearchScrollRestoration } from './create-search-scroll-restoration';
import {
  createMobileSearchSuggestions,
  focusSearchAtEnd,
  MobileSearchStarters,
  MobileSearchSuggestionRows,
} from './MobileSearchStarters';
import { type MobileSearchSession, SearchState } from './mobileSearchState';
import { useTypedSearch } from './use-typed-search';

/** The name a channel result shows, which names the channel it opens until
 * the channel list loads, as an inbox row's name does. A full-text message
 * hit carries its channel's name. */
function channelFallbackName(entity: EntityData): string | undefined {
  if (entity.type === 'channel') return entity.name || undefined;
  if (entity.type === 'channel_message') return entity.channelName || undefined;
  return undefined;
}

/** What the name results search for: the words and the category, and what
 * the typed `type:` leaves out of the category or lists beyond it. */
type NameSearch = {
  query: string;
  category: EntitySearchCategory;
  leaveOut?: readonly Bucket[];
  alsoList?: readonly Bucket[];
};

/**
 * The name results a query's operators leave: `type:` alone narrows them to
 * its category, words or not; any other operator, Mail's among them, narrows
 * past what a name match can be checked against, so the search lists full
 * text instead, as the Search view hides its name matches. Operators still
 * being typed stay out of the name search.
 */
export function nameSearch(parts: SearchQueryParts): NameSearch | undefined {
  if (parts.read.groups.some((group) => group.name !== 'type'))
    return undefined;
  // The words leave no name to match when Mail's operators took them.
  if (parts.read.terms.length > 0 && parts.nameText === '') return undefined;
  const indexes = searchOperatorIndexes(parts.read);
  const only = indexes.length === 1 ? indexes[0] : undefined;
  const category =
    indexes.length === SEARCH_OPERATOR_TYPES.length
      ? 'all'
      : only && searchIndexCategory(only);
  if (!category) return undefined;
  // Typed words keep their quotes, which rank exact names first.
  const query =
    parts.read.operators === 0 ? parts.nameServiceText : parts.nameText;
  const leaveOut = only && searchIndexLeavesOut(only);
  const alsoList = only && searchIndexAlsoLists(only);
  return channelNameSearch({
    query,
    category,
    ...(leaveOut ? { leaveOut } : {}),
    ...(alsoList ? { alsoList } : {}),
  });
}

/** `#name` searches Channels for the name from All or Channels, as Command-K
 * does. */
export function channelNameSearch(search: NameSearch): NameSearch {
  if (search.category !== 'all' && search.category !== 'channels')
    return search;
  const name = channelNameQuery(search.query);
  return name === undefined ? search : { query: name, category: 'channels' };
}

/** How long typing pauses before the name results follow the field. Ranking
 * and listing them, and the cache and contact reads they start, cost more
 * than a keystroke can carry on a phone, so the field echoes each key first.
 * Longer than the gap between keys in steady typing, so that typing skips the
 * search instead of running it after every key. */
export const NAME_SEARCH_DEBOUNCE_MS = 250;

const NAME_ROW_WIDTHS: readonly SkeletonWidth[] = [
  '3/5',
  '2/5',
  '1/2',
  '2/3',
  '1/3',
  '1/2',
];

/** Name-result rows at the touch row height: icon and name. */
function MobileSearchRowsSkeleton(props: { label: string }) {
  return (
    <Skeleton.Root label={props.label} class="flex flex-col">
      <For each={NAME_ROW_WIDTHS}>
        {(width) => (
          <div class="flex min-h-11 items-center gap-2 px-3">
            <Skeleton.Box radius="sm" class="size-5" />
            <Skeleton.Line width={width} />
          </div>
        )}
      </For>
    </Skeleton.Root>
  );
}

/** A name result's row: the same result object across keystrokes, its
 * fields updated in place, so the icon and its queries stay mounted. */
function MobileNameResultRow(props: {
  item: QuickAccessItem;
  onSelect: (item: QuickAccessItem) => void;
}) {
  const item = createSearchRowItem(() => props.item);
  return (
    <CommandMenuListItem
      class="min-h-11"
      onClick={() => props.onSelect(item())}
    >
      <ItemDisplay item={item()} />
    </CommandMenuListItem>
  );
}

function MobileNameResults(props: {
  session: MobileSearchSession;
  accountId: string;
  /** What the field asks for now; the search below follows it once typing
   * pauses. */
  shown: Accessor<NameSearch>;
  query: Accessor<string>;
  category: Accessor<EntitySearchCategory>;
  leaveOut: Accessor<readonly Bucket[] | undefined>;
  alsoList: Accessor<readonly Bucket[] | undefined>;
}) {
  const state = props.session;
  const [virtualizer, setVirtualizer] = createSignal<VirtualizerHandle>();
  const [container, setContainer] = createSignal<HTMLDivElement>();
  const category = props.category;
  const source = useEntitySearch(props.query, category, {
    enabled: () => true,
    contactDiscovery: useCrmContactDiscovery,
    serviceSearch: useCommandServiceSearch,
    alsoList: props.alsoList,
  });
  usePending('search.names', source.isLoadingEntities);
  usePending('search.rank', source.isSettling);
  let previousWindow: string | undefined;
  let previousWindowQuery = '';
  createEffect(
    on(
      () => source.pagination.windowKey(),
      (key) => {
        if (key === undefined) return;
        if (
          previousWindow !== undefined &&
          key !== previousWindow &&
          previousWindowQuery === props.query()
        )
          virtualizer()?.scrollTo(0);
        previousWindow = key;
        previousWindowQuery = props.query();
      }
    )
  );
  useDatabaseDiscoverySync(() => true);
  const listed = createMemo(() => {
    const leaveOut = props.leaveOut();
    return leaveOut
      ? source.items().filter((item) => !leaveOut.includes(item.bucket))
      : source.items();
  });
  // Sources republish equal rows (a cache answer that matches the rows
  // already listed, a contact list read again); those need no new ranking.
  const rankInput = createMemo(listed, undefined, { equals: sameRankInput });
  const ranked = createMemo(() => source.rankItems(rankInput(), props.query()));
  // Pagination and scroll restoration take each new list for a finished
  // page, even one that added no row, so every republish lists anew.
  const incoming = createMemo(() => {
    listed();
    return [...ranked()];
  });
  const itemKey = (item: QuickAccessItem) =>
    commandSearchResultKey(item, props.accountId);
  const results = createSearchResultWindow({
    key: 'mobileSearch.nameOrder',
    accountId: () => props.accountId,
    query: props.query,
    category,
    items: incoming,
    itemKey,
    discard: source.hasAuthoritativeError,
  });
  const items = results.items;
  // The VList keys rows by object: list result keys, so a result's row, and
  // its icon's queries, stay mounted across keystrokes.
  const rows = createSearchRows(items, itemKey);
  const searchingLine = createSearchingLine(
    source.isSearchingEntities,
    () => items().length > 0
  );
  // The rows loaded so far can all be ones the typed `type:` leaves out while
  // the search still answers.
  const stillLoading = () => source.isLoadingEntities() || source.isSettling();
  const restoration = createSearchScrollRestoration({
    key: 'mobileSearch.nameScroll',
    accountId: () => props.accountId,
    query: props.query,
    category,
    items,
    ready: () => !!virtualizer() || items().length === 0,
    busy: () => source.isSettling() || source.pagination.isLoadingMore(),
    failed: source.hasError,
    hasMore: source.pagination.hasMore,
    loadMore: source.pagination.loadMore,
    read: () => {
      const handle = virtualizer();
      const offset = handle?.scrollOffset ?? 0;
      const index = handle?.findItemIndex(offset) ?? 0;
      const item = items()[index];
      return {
        id: item ? itemKey(item) : undefined,
        offset,
        within: offset - (handle?.getItemOffset(index) ?? 0),
      };
    },
    apply: (anchor) => {
      const handle = virtualizer();
      if (!handle) return !anchor.id && items().length === 0;
      if (!anchor.id) {
        handle.scrollTo(anchor.offset);
        return true;
      }
      const index = items().findIndex((item) => itemKey(item) === anchor.id);
      if (index < 0) return false;
      handle.scrollToIndex(index, { align: 'start', offset: anchor.within });
      return true;
    },
  });
  const loadMoreNearEnd = createSearchPagination({
    items: incoming,
    enabled: restoration.paginationAllowed,
    container,
    remaining: () => {
      const handle = virtualizer();
      return items().length === 0
        ? 0
        : handle
          ? handle.scrollSize - handle.scrollOffset - handle.viewportSize
          : undefined;
    },
    hasMore: source.pagination.hasMore,
    busy: () =>
      source.isSettling() ||
      source.pagination.isLoadingMore() ||
      source.hasError(),
    loadMore: source.pagination.loadMore,
  });
  const { openWithSplit } = useSplitLayout();
  const panel = useSplitPanelOrThrow();
  const openDirectMessage = useOpenDirectMessage();
  const open = async (item: QuickAccessItem) => {
    await Telemetry.span('mobile.search.open', async (span) => {
      span.setAttr('entity.id', item.id);
      span.setAttr('entity.type', item.bucket);
      if (item.kind === 'entity' && item.bucket === 'initiative') {
        openWithSplit({
          type: 'component',
          id: projectRouteId({ id: item.id, section: 'overview' }),
        });
      } else if (item.kind === 'user') {
        await openDirectMessage(item.id, { parentSpan: span });
      } else {
        await openEntityInSplitFromUnifiedList(item.data, {
          splitHandle: panel.handle,
          channelFallbackName: channelFallbackName(item.data),
        });
      }
    });
  };
  const select = async (item: QuickAccessItem) => {
    results.preserveOrder();
    try {
      await open(item);
    } catch {
      toast.failure(t('commandMenu.unableToOpenResult'));
    }
  };
  return (
    <div
      ref={setContainer}
      onWheel={restoration.cancel}
      onTouchStart={restoration.cancel}
      onPointerDown={restoration.cancel}
      class="flex h-full min-h-0 flex-col px-3 touch:pt-(--mobile-content-inset-top) touch:pb-(--mobile-content-inset-bottom)"
    >
      <Show
        when={
          state.query().trim() &&
          props.shown().query.trim() &&
          props.shown().category !== 'projects'
        }
      >
        <div
          data-keep-keyboard
          onPointerDown={(event) => event.preventDefault()}
          onMouseDown={(event) => event.preventDefault()}
        >
          <CommandMenuListItem
            class="min-h-11"
            onClick={() => state.searchFullText(props.shown().category)}
          >
            <span class="truncate">
              {t('commandMenu.searchFullTextFor', {
                query: state.query().trim(),
              })}
            </span>
          </CommandMenuListItem>
        </div>
      </Show>
      <Show when={items().length > 0}>
        <VList
          ref={setVirtualizer}
          data={rows.keys()}
          role="region"
          aria-label={t('commandMenu.searchResults')}
          class="min-h-0 flex-1 overscroll-none"
          onScroll={loadMoreNearEnd}
        >
          {(key) => (
            <Show when={rows.item(key)}>
              {(item) => (
                <MobileNameResultRow
                  item={item()}
                  onSelect={(selected) =>
                    fireAndForget(select(selected), 'mobile-search')
                  }
                />
              )}
            </Show>
          )}
        </VList>
      </Show>
      <Show when={searchingLine.present()}>
        <p
          ref={searchingLine.fadeIn}
          role="status"
          class="px-2 py-2 text-sm text-ink-muted"
        >
          {t('commandMenu.searching')}
        </p>
      </Show>
      <Show when={stillLoading() && items().length === 0}>
        <MobileSearchRowsSkeleton label={t('commandMenu.loading')} />
      </Show>
      <Show when={!stillLoading() && items().length === 0}>
        <p class="p-3 text-ink-muted">{t('commandMenu.noResults')}</p>
      </Show>
    </div>
  );
}

function MobileFullTextResults(props: {
  session: MobileSearchSession;
  accountId: string;
  operatorLookup: Accessor<SearchOperatorLookup>;
  /** The field reads search operators; otherwise its pills pick a category. */
  typedSearch: boolean;
}) {
  const state = props.session;
  const typedSearch = props.typedSearch;
  const category = () => (typedSearch ? 'all' : state.category());
  // The member a result was found by shows beside its name, as in Search.
  const members = searchMemberSources(useOptionalSearchContext(), useUserId());
  const search = typedSearch
    ? createMobileFullTextSearch(
        state.query,
        props.operatorLookup,
        state.bindings,
        members
      )
    : createMobileCategoryFullTextSearch(state.query, state.category, members);
  usePending('search.full-text', search.isSettling);
  // A search that waits for a word says so, as the Search view does.
  const waitMessage = () => {
    const reason = search.waits();
    return reason ? searchWaitMessage(reason) : undefined;
  };
  // Why a search found nothing, read as the Search view reads it: an
  // operator that names nothing, with a fix, two that share no kind of item,
  // or a Mail folder search never holds, which Mail opens.
  const empty = createSearchEmptyReading({
    text: state.query,
    bindings: state.bindings,
    lookup: props.operatorLookup,
    enabled: () => typedSearch,
  });
  const openFolder = useOpenMailFolder();
  const emptyMessage = () => {
    const operator = empty.unmatched();
    if (operator) return unmatchedSearchMessage(operator);
    const operators = empty.apart();
    return operators ? apartSearchMessage(operators) : waitMessage();
  };
  const hasAuthoritativeError = () =>
    !!search.error() && !isTransientRequestError(search.error());
  const panel = useSplitPanelOrThrow();
  const [container, setContainer] = createSignal<HTMLDivElement>();
  const [layoutReady, setLayoutReady] = createSignal(false);
  const incoming = createMemo(() => (search.isSettling() ? [] : search.data()));
  const results = createSearchResultWindow({
    key: 'mobileSearch.fullTextOrder',
    accountId: () => props.accountId,
    query: state.query,
    category,
    items: incoming,
    discard: hasAuthoritativeError,
  });
  // An empty list reads on by itself through pages that held no match, so it
  // is still searching until a page brings a row or the pages run out, as the
  // Search view says Searching while it reads on.
  const readingOn = () =>
    results.items().length === 0 && search.hasNextPage() && !search.error();
  usePending('search.full-text.pages', readingOn);
  // Page selection rematerializes entities; retain row identity as pages append.
  const rows = createSoupRowStore(results.items);
  const restoration = createSearchScrollRestoration({
    key: 'mobileSearch.fullTextScroll',
    accountId: () => props.accountId,
    query: state.query,
    category,
    items: results.items,
    ready: layoutReady,
    busy: () => search.isSettling() || search.isFetchingNextPage(),
    failed: () => !!search.error(),
    hasMore: search.hasNextPage,
    loadMore: search.fetchNextPage,
    read: () => {
      const list = container();
      const top = list?.getBoundingClientRect().top ?? 0;
      const row = Array.from(
        list?.querySelectorAll<HTMLElement>('[data-mobile-search-id]') ?? []
      ).find((element) => element.getBoundingClientRect().bottom > top);
      return {
        id: row?.dataset.mobileSearchId,
        offset: list?.scrollTop ?? 0,
        within: row ? top - row.getBoundingClientRect().top : 0,
      };
    },
    apply: (anchor) => {
      const list = container();
      if (!list) return false;
      if (!anchor.id) {
        list.scrollTop = anchor.offset;
        return true;
      }
      const row = Array.from(
        list.querySelectorAll<HTMLElement>('[data-mobile-search-id]')
      ).find((element) => element.dataset.mobileSearchId === anchor.id);
      if (!row) return false;
      list.scrollTop +=
        row.getBoundingClientRect().top -
        list.getBoundingClientRect().top +
        anchor.within;
      return true;
    },
  });
  const loadMoreNearEnd = createSearchPagination({
    items: incoming,
    enabled: restoration.paginationAllowed,
    container,
    remaining: () => {
      const list = container();
      return list
        ? list.scrollHeight - list.scrollTop - list.clientHeight
        : undefined;
    },
    hasMore: search.hasNextPage,
    busy: () =>
      search.isSettling() || search.isFetchingNextPage() || !!search.error(),
    loadMore: search.fetchNextPage,
  });
  const open = async (entity: EntityData, location?: SearchLocation) => {
    results.preserveOrder();
    try {
      await Telemetry.span('mobile.search.open', async (span) => {
        span.setAttr('entity.id', entity.id);
        span.setAttr('entity.type', entity.type);
        span.setAttr('search.content_hit', !!location);
        await openEntityInSplitFromUnifiedList(entity, {
          splitHandle: panel.handle,
          location,
          channelFallbackName: channelFallbackName(entity),
        });
      });
    } catch {
      toast.failure(t('commandMenu.unableToOpenResult'));
    }
  };
  return (
    <div
      ref={setContainer}
      role="region"
      aria-label={t('commandMenu.searchResults')}
      onScroll={loadMoreNearEnd}
      onWheel={restoration.cancel}
      onTouchStart={restoration.cancel}
      onPointerDown={restoration.cancel}
      class="soup-list h-full overflow-y-auto overscroll-none [overflow-anchor:none] touch:pt-(--mobile-content-inset-top) touch:pb-(--mobile-content-inset-bottom)"
    >
      <ListEntityMetadataQueryProvider>
        <ListLayoutProvider
          ref={container}
          onMeasured={() => setLayoutReady(true)}
        >
          <StaticMarkdownContext>
            <For each={rows()}>
              {(entity) => (
                <ListEntity
                  entity={entity}
                  ref={(element) => {
                    element.dataset.mobileSearchId = entity.id;
                  }}
                  hideCheckbox
                  hideContentHits={false}
                  onClick={() => fireAndForget(open(entity), 'mobile-search')}
                  onContentHitClick={(event, location) => {
                    event.stopPropagation();
                    fireAndForget(open(entity, location), 'mobile-search');
                  }}
                />
              )}
            </For>
          </StaticMarkdownContext>
        </ListLayoutProvider>
      </ListEntityMetadataQueryProvider>
      <Show
        when={
          (search.isSettling() || readingOn()) && results.items().length === 0
        }
      >
        <SoupListSkeleton label={t('commandMenu.searching')} count={6} />
      </Show>
      <Show when={search.error()}>
        <p role="alert" class="p-3 text-ink-muted">
          {t('commandMenu.searchFailed')}
        </p>
        <Button
          variant="ghost"
          onClick={() => fireAndForget(search.refetch(), 'mobile-search')}
        >
          {t('commandMenu.retry')}
        </Button>
      </Show>
      <Show
        when={
          !search.isSettling() &&
          !readingOn() &&
          !search.error() &&
          results.items().length === 0
        }
      >
        <Show
          when={empty.unsearchedFolder()}
          fallback={
            <>
              <p class="p-3 text-ink-muted">
                {emptyMessage() ?? t('commandMenu.noResults')}
              </p>
              <Show when={empty.fix()}>
                {(found) => (
                  <Button
                    variant="ghost"
                    onClick={() => {
                      state.setQuery(found().text);
                      focusSearchAtEnd();
                    }}
                  >
                    {t('searchResults.didYouMean', { name: found().label })}
                  </Button>
                )}
              </Show>
            </>
          }
        >
          {(folder) => (
            <>
              <p class="p-3 text-ink-muted">
                {t('searchResults.unsearchedFolder', {
                  folder: EMAIL_TAB_LABELS[folder()],
                })}
              </p>
              <Button
                variant="ghost"
                onClick={(event) => openFolder(folder(), event)}
              >
                {t('searchResults.openFolder', {
                  folder: EMAIL_TAB_LABELS[folder()],
                })}
              </Button>
            </>
          )}
        </Show>
      </Show>
    </div>
  );
}

/**
 * The dock owns the input; only the result subtree changes search modes.
 * Persistent prompts wait while results are presented, so they never cover
 * the last rows above the search bar.
 */
export function MobileSearchResults() {
  const session = createMobileSearchEntry();
  const operatorLookup = createSearchOperatorLookup(
    createTagOptions(),
    session.query
  );
  // A tag or channel name typed across words reads whole once it's known.
  const parts = createMemo(() =>
    searchQueryParts(
      session.query(),
      session.bindings(),
      undefined,
      searchOperatorKnownNames(operatorLookup())
    )
  );
  const typedSearch = useTypedSearch();
  // Without typed search the query is all words, in the pills' category.
  const names = createMemo(() =>
    typedSearch()
      ? nameSearch(parts())
      : channelNameSearch({
          query: session.query(),
          category: session.category(),
        })
  );
  const suggestions = createMobileSearchSuggestions(
    session.query,
    session.setQuery
  );
  const universalInputEnabled = useUniversalInputEnabled();
  const accountId = useUserId();
  const authenticated = useIsAuthenticated();
  return (
    <div
      class="relative size-full min-h-0 min-w-0"
      data-holds-prompts
      style={{
        '--mobile-content-inset-top': 'calc(var(--safe-top, 0px) + 3.75rem)',
      }}
    >
      <Show when={!universalInputEnabled() || !session.universalInputActive()}>
        <Show
          when={typedSearch()}
          fallback={<MobileViewsRow session={session} />}
        >
          <MobileSearchStarters
            query={session.query}
            setQuery={session.setQuery}
            bindings={session.bindings}
          />
        </Show>
        <Show when={authenticated() === true ? accountId() : undefined} keyed>
          {(id) => (
            <Suspense
              fallback={
                <div class="touch:pt-(--mobile-content-inset-top)">
                  <MobileSearchRowsSkeleton label={t('commandMenu.loading')} />
                </div>
              }
            >
              <Show
                when={!typedSearch() || !suggestions.showing()}
                fallback={
                  <MobileSearchSuggestionRows
                    suggestions={suggestions}
                    front={() =>
                      SearchState.isOpen() && SearchState.session() === session
                    }
                  />
                }
              >
                <Switch>
                  <Match when={session.mode() !== 'full-text' && names()}>
                    {(search) => {
                      // The name results read their search in computations
                      // that can run in the update that ends this match,
                      // where reading the match throws: they read it here,
                      // kept at its last value once it ends.
                      const current = createMemo(
                        (last: NameSearch) => names() || last,
                        untrack(search)
                      );
                      // The search follows typed words once typing pauses;
                      // a change that keeps the words (a category pill, a
                      // finished `type:`) or clears them applies at once.
                      const settledQuery = debouncedDependent(
                        () => current().query,
                        NAME_SEARCH_DEBOUNCE_MS
                      );
                      const searched = createMemo(
                        (last: NameSearch) => {
                          const now = current();
                          return now.query === settledQuery() ||
                            !now.query.trim()
                            ? now
                            : last;
                        },
                        untrack(current),
                        { equals: deepEqual }
                      );
                      return (
                        <MobileNameResults
                          session={session}
                          accountId={id}
                          shown={current}
                          query={() => searched().query}
                          category={() => searched().category}
                          leaveOut={() => searched().leaveOut}
                          alsoList={() => searched().alsoList}
                        />
                      );
                    }}
                  </Match>
                  <Match when={typedSearch()}>
                    <MobileFullTextResults
                      session={session}
                      accountId={id}
                      operatorLookup={operatorLookup}
                      typedSearch
                    />
                  </Match>
                  <Match when={!typedSearch()}>
                    <MobileFullTextResults
                      session={session}
                      accountId={id}
                      operatorLookup={operatorLookup}
                      typedSearch={false}
                    />
                  </Match>
                </Switch>
              </Show>
            </Suspense>
          )}
        </Show>
        <MobileTopEdgeFade />
      </Show>
    </div>
  );
}
