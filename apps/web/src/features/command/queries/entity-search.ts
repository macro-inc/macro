import { SERVICE_SEARCH_DEBOUNCE_MS } from '@app/features/soup/search/service-debounce';
import { shownMatchedMember } from '@app/features/soup/search/utils';
import {
  type Bucket,
  type QuickAccessItem,
  useQuickAccess,
} from '@core/context/quickAccess';
import { filterQuickAccessItems } from '@core/context/quickAccess/entity-search';
import { type EntityItem, exclude } from '@core/context/quickAccess/types';
import { useUserId } from '@core/context/user';
import { visitFrecencyScorer } from '@core/internal/visit-frecency';
import { debouncedDependent } from '@core/util/debounce';
import { sortByFrecency } from '@core/util/frecency';
import { isTransientRequestError } from '@core/util/request-error';
import { Telemetry } from '@macro-inc/observability';
import { useTeamMembers } from '@queries/team/members';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import { contactCommandItems, mergeCommandPeople } from '../contact-items';
import {
  listOutsidePeopleLast,
  rankCommandSearchItems,
} from '../rank-command-search-items';
import type { CategoryFilter } from '../types';
import {
  type CommandContactSource,
  type CommandMenuItem,
  isEntityItem,
} from '../useCommandItems';

/**
 * How long a typed search waits for the local cache before the search service
 * is asked too. A cache that is starting, busy, or changing owner can hold a
 * search for many seconds; the `@` menu's people wait as long before they
 * read the server.
 */
export const CACHE_SEARCH_BUDGET_MS = 2_000;

/** The search service's names for a typed search, as Cmd+K rows. */
export type CommandServiceSearchSource = {
  items: Accessor<EntityItem[]>;
  /** Asked for the text: active, the service on, and text it searches. */
  isAsking: Accessor<boolean>;
  isLoading: Accessor<boolean>;
  error: Accessor<unknown>;
};

/** Searches the search service for a category's names: `text`, narrowed to
 * the `type:` names given (none for every kind). */
export type CommandServiceSearch = (
  search: Accessor<string>,
  active: Accessor<boolean>,
  types: Accessor<readonly string[] | undefined>
) => CommandServiceSearchSource;

/**
 * The `type:` names a category's service search is narrowed to, so its page
 * limit counts only the kinds the category lists. All asks for every kind; a
 * category the service doesn't list (people, projects) isn't asked.
 */
const SERVICE_TYPES_BY_CATEGORY: Partial<
  Record<EntitySearchCategory, readonly string[]>
> = {
  channels: ['channel'],
  dms: ['channel'],
  documents: ['doc', 'folder'],
  tasks: ['task'],
  chats: ['agent'],
};

export type EntitySearchCategory =
  | Exclude<CategoryFilter, 'commands'>
  | 'email';
const QUICK_ACCESS_BUCKETS_BY_CATEGORY: Partial<
  Record<EntitySearchCategory, Bucket[]>
> = {
  all: exclude('person', 'initiative', 'crm_contact', 'routine'),
  email: ['email'],
  channels: ['channel'],
  dms: ['dm'],
  documents: ['note', 'document', 'snippet', 'project', 'database', 'form'],
  tasks: ['task'],
  // Agent sessions are the Agents tab's rows; legacy AI chats stay listed.
  chats: ['agent_session', 'chat'],
  projects: ['initiative'],
  people: ['person'],
};
const CONTACT_CATEGORIES = new Set<EntitySearchCategory | 'commands'>([
  'all',
  'dms',
  'people',
]);

function sameIdSet(previous: ReadonlySet<string>, next: ReadonlySet<string>) {
  if (previous.size !== next.size) return false;

  for (const id of next) {
    if (!previous.has(id)) return false;
  }
  return true;
}

function sameBuckets(
  previous: readonly Bucket[] | undefined,
  next: readonly Bucket[] | undefined
) {
  if (!previous || !next) return previous === next;
  return (
    previous.length === next.length &&
    previous.every((bucket, index) => bucket === next[index])
  );
}

function showInRecencyList(item: CommandMenuItem): boolean {
  return item.bucket !== 'crm_company' || item.timestamps.viewedAt != null;
}

/** The search service's rows, answered for `answeredFor`, while its answer
 * for `text` loads: the ones whose names still match `text`, each word as an
 * unbroken run, as the cache matches Cmd+K's words. */
export function pendingServiceItems(
  rows: QuickAccessItem[],
  text: string,
  answeredFor: string
): QuickAccessItem[] {
  return text === answeredFor
    ? rows
    : filterQuickAccessItems(rows, text, undefined, {
        unbrokenTermsOnly: true,
      });
}

/** The rows `withMatchedMembers` annotated, by the row they came from. */
export type ShownMembers = WeakMap<
  EntityItem,
  { member: string; item: EntityItem }
>;

/** Cmd+K's rows, each channel row a typed search found through another
 * member carrying that member (`matchedMember`) to show beside its name. A
 * row keeps its object in `shown` while its member stays, so it isn't
 * redrawn on every keystroke. */
export function withMatchedMembers<T extends CommandMenuItem>(
  items: T[],
  query: string,
  viewerId: string | undefined,
  shown: ShownMembers
): T[] {
  if (!query.trim()) return items;
  let annotatedAny = false;
  const annotated = items.map((item): T => {
    if (!isEntityItem(item) || item.data.type !== 'channel') return item;
    const member = shownMatchedMember(
      item.data,
      {
        participantIds: item.data.participantIds,
        outsideMembers: item.data.outsideMembers,
      },
      viewerId,
      query
    );
    if (!member) return item;
    annotatedAny = true;
    const kept = shown.get(item);
    if (kept?.member === member) return kept.item as T;
    const next: T = { ...item, matchedMember: member };
    shown.set(item, { member, item: next as EntityItem });
    return next;
  });
  return annotatedAny ? annotated : items;
}

/** The buckets a category's name search lists, with `alsoList` beyond them. */
export function entitySearchBuckets(
  category: EntitySearchCategory | 'commands',
  options: {
    typed: boolean;
    excludeEmails?: boolean;
    alsoList?: readonly Bucket[];
  }
): Bucket[] | undefined {
  let buckets =
    category === 'commands'
      ? undefined
      : QUICK_ACCESS_BUCKETS_BY_CATEGORY[category];
  if (!buckets) return;
  if ((category === 'all' || category === 'dms') && options.typed) {
    buckets = [...buckets, 'person'];
  }
  // Like people, projects and routines join All only for typed searches;
  // the empty recency list leaves projects to the Projects category, and
  // routines have no view history to rank them among recent items.
  if (category === 'all' && options.typed) {
    buckets = [...buckets, 'initiative', 'routine'];
  }
  const listed = buckets;
  const extra = (options.alsoList ?? []).filter(
    (bucket) => !listed.includes(bucket)
  );
  if (extra.length > 0) buckets = [...listed, ...extra];
  return options.excludeEmails
    ? buckets.filter((bucket) => bucket !== 'email')
    : buckets;
}

/** Shared entity composition; desktop commands and session state stay with their host. */
export function useEntitySearch(
  query: Accessor<string>,
  categoryFilter: Accessor<EntitySearchCategory | 'commands'>,
  options: {
    enabled: Accessor<boolean>;
    excludeEmails?: boolean;
    contactDiscovery?: (
      search: Accessor<string>,
      active: Accessor<boolean>
    ) => CommandContactSource;
    /** Names from the search service, asked while the cache isn't answering. */
    serviceSearch?: CommandServiceSearch;
    /** Buckets listed beyond the category's own. */
    alsoList?: Accessor<readonly Bucket[] | undefined>;
  }
) {
  const quickAccess = useQuickAccess();
  const searchActive = options.enabled;
  const scopedSearchTerm = () => (searchActive() ? query() : '');
  const hasQuery = createMemo(() => scopedSearchTerm().trim().length > 0);
  const listBuckets = createMemo(
    (): Bucket[] | undefined => {
      if (!searchActive()) return;
      const category = categoryFilter();
      return entitySearchBuckets(category, {
        typed: (category === 'all' || category === 'dms') && hasQuery(),
        excludeEmails: options.excludeEmails,
        alsoList: options.alsoList?.(),
      });
    },
    undefined,
    // The added buckets make a new list each run; the same buckets keep the
    // list they already read.
    options.alsoList ? { equals: sameBuckets } : undefined
  );
  const activeList = createMemo(() => {
    const buckets = listBuckets();
    if (!buckets) return;
    return quickAccess.useList({
      buckets,
      searchTerm: scopedSearchTerm,
      unbrokenTermsOnly: true,
      enabled: searchActive,
      peopleMode: 'command',
      excludeSelf: true,
    });
  });
  // The cache answers typed searches alone while it can. Once it has failed
  // one, or not answered it within a short budget (starting, busy, or changing
  // owner), the search service is asked too, as the people rows read the
  // server when the cache misses theirs. That holds until the query is
  // cleared; a late cache answer still joins the rows.
  const [cacheLate, setCacheLate] = createSignal(false);
  createEffect(() => {
    const list = activeList();
    if (!options.serviceSearch || !list || !hasQuery()) {
      setCacheLate(false);
      return;
    }
    if (list.error()) {
      setCacheLate(true);
      return;
    }
    if (untrack(cacheLate) || !list.isSearching?.()) return;
    const timer = setTimeout(() => setCacheLate(true), CACHE_SEARCH_BUDGET_MS);
    onCleanup(() => clearTimeout(timer));
  });
  const serviceTypes = () => {
    const picked = categoryFilter();
    return picked === 'all' || picked === 'commands'
      ? undefined
      : SERVICE_TYPES_BY_CATEGORY[picked];
  };
  const serviceCovers = () =>
    categoryFilter() === 'all' || serviceTypes() !== undefined;
  const serviceActive = () => cacheLate() && hasQuery() && serviceCovers();
  // The service is asked once typing pauses, as Search asks it, not on every
  // keystroke; until then its rows are the ones that still match the text.
  const serviceText = debouncedDependent(
    () => scopedSearchTerm().trim(),
    SERVICE_SEARCH_DEBOUNCE_MS
  );
  const service = options.serviceSearch?.(
    serviceText,
    serviceActive,
    serviceTypes
  );
  const serviceItems = createMemo((): QuickAccessItem[] => {
    const buckets = new Set(listBuckets() ?? []);
    const rows = (service?.items() ?? []).filter((item) =>
      buckets.has(item.bucket)
    );
    const text = scopedSearchTerm().trim();
    return pendingServiceItems(rows, text, serviceText());
  });
  const serviceLoading = () => serviceActive() && !!service?.isLoading();
  // One span per query the search service is asked for: why the cache was
  // passed over, and how the service answered.
  createEffect(
    on([() => !!service?.isAsking(), serviceText], ([asking, term]) => {
      if (!asking || !service || !term) return;
      const span = Telemetry.span('command.search_service_fallback');
      span.setAttr('search.query_length', term.length);
      span.setAttr(
        'search.fallback_reason',
        untrack(() => activeList()?.error()) ? 'cache_error' : 'cache_late'
      );
      let ended = false;
      const end = (outcome: 'answered' | 'error' | 'superseded') => {
        if (ended) return;
        ended = true;
        span.setAttr('search.outcome', outcome);
        span.end();
      };
      createEffect(() => {
        if (service.isLoading()) return;
        if (service.error()) {
          span.error('Cmd+K search service fallback failed');
          end('error');
          return;
        }
        span.setAttr('search.result_count', untrack(serviceItems).length);
        end('answered');
      });
      onCleanup(() => end('superseded'));
    })
  );
  const contactsActive = () =>
    searchActive() && CONTACT_CATEGORIES.has(categoryFilter()) && hasQuery();
  const contacts = options?.contactDiscovery?.(
    scopedSearchTerm,
    contactsActive
  );
  const people = {
    users: () => [
      ...(activeList()
        ?.items()
        .filter((item) => item.kind === 'user') ?? []),
      ...(contacts?.users?.() ?? []),
    ],
    directMessages: quickAccess.useList('dm').items,
    viewerId: useUserId(),
  };
  const contactItems = createMemo((): QuickAccessItem[] =>
    contacts && contactsActive()
      ? contactCommandItems({
          contacts: contacts.contacts(),
          users: people.users(),
          directMessages: people.directMessages(),
          viewerId: people.viewerId(),
        })
      : []
  );
  const contactItemIds = createMemo(
    () => new Set(contactItems().map((item) => item.id)),
    undefined,
    { equals: sameIdSet }
  );
  // The cache's rows, then the search service's that it hasn't listed.
  const cachedItems = (): QuickAccessItem[] => {
    const cached = activeList()?.items() ?? [];
    const fromService = serviceItems();
    if (fromService.length === 0) return cached;
    const listed = new Set(cached.map((item) => item.id));
    return [...cached, ...fromService.filter((item) => !listed.has(item.id))];
  };
  const withDiscovery = <T extends CommandMenuItem>(
    baseItems: T[]
  ): (T | QuickAccessItem)[] => {
    // A contact's row keeps its CRM name searchable, so it replaces the same
    // conversation listed under its own name.
    const contactIds = contactItemIds();
    const discovered = [
      ...baseItems.filter((item) => !contactIds.has(item.id)),
      ...contactItems(),
    ];
    return CONTACT_CATEGORIES.has(categoryFilter()) && query().trim()
      ? mergeCommandPeople(
          discovered,
          people.directMessages(),
          people.viewerId()
        )
      : discovered;
  };

  const shownMembers: ShownMembers = new WeakMap();
  const team = useTeamMembers(searchActive);
  const teammateIds = createMemo(
    () => new Set(team.users().map((user) => user.id)),
    undefined,
    { equals: sameIdSet }
  );
  const rankItems = <T extends CommandMenuItem>(
    items: T[],
    queryText: string
  ): T[] => {
    // Read in the ranking memo: a recorded open re-ranks the list.
    const visitScore = visitFrecencyScorer(people.viewerId());
    if (!queryText.trim())
      // Most opened first; a row with no recorded opens counts as opened once
      // at its last view, so recent rows keep their place among the rest.
      return listOutsidePeopleLast(
        sortByFrecency(items.filter(showInRecencyList), (item) =>
          visitScore(item.id, item.sortTimestamp)
        ),
        {
          teammateIds: teammateIds(),
          viewerId: people.viewerId(),
        }
      );
    return withMatchedMembers(
      rankCommandSearchItems(items, queryText, {
        visitScore: (id) => visitScore(id),
        preserveAdditionalEntityMatches:
          quickAccess.usesRecordSelection() ||
          quickAccess.usesSearchProjection(),
        preservedIds: contactItemIds(),
        teammateIds: teammateIds(),
        viewerId: people.viewerId(),
      }),
      queryText,
      people.viewerId(),
      shownMembers
    );
  };

  return {
    items: () => withDiscovery(cachedItems()),
    cachedItems,
    withDiscovery,
    rankItems,
    isSettling: () =>
      !!activeList()?.isLoading() ||
      serviceLoading() ||
      (contactsActive() && (contacts?.isLoading() ?? false)),
    hasError: () =>
      !!activeList()?.error() || (contactsActive() && !!contacts?.error()),
    hasAuthoritativeError: () => {
      const contactError = contactsActive() ? contacts?.error() : undefined;
      return !!contactError && !isTransientRequestError(contactError);
    },
    isLoadingEntities: () =>
      (!!activeList()?.isLoading() && cachedItems().length === 0) ||
      (serviceLoading() && cachedItems().length === 0) ||
      (contactsActive() && (contacts?.isLoading() ?? false)),
    // Rows from other sources can be listed before the cache has answered a
    // typed query, so its documents are still to come; once the search
    // service has answered for a cache that is late, they are listed.
    isSearchingEntities: () =>
      hasQuery() &&
      !!activeList()?.isSearching?.() &&
      !(service?.isAsking() && !service.isLoading()),
    pagination: {
      windowKey: () => {
        if (
          activeList()?.isLoading() ||
          (contactsActive() && contacts?.isLoading())
        )
          return;
        // People and contact matches grow in place for a query, so the
        // window is the query: a source answering late is not a new window.
        return activeList()?.windowKey?.() ||
          (contactsActive() && contacts?.windowKey?.())
          ? scopedSearchTerm()
          : undefined;
      },
      hasMore: () =>
        (activeList()?.hasMore() ?? false) ||
        (contactsActive() && (contacts?.hasMore() ?? false)),
      isLoadingMore: () =>
        (activeList()?.isLoadingMore() ?? false) ||
        (contactsActive() && (contacts?.isLoadingMore() ?? false)),
      loadMore: async () => {
        await Promise.all([
          activeList()?.loadMore(),
          contactsActive() ? contacts?.loadMore() : undefined,
        ]);
      },
    },
  };
}
