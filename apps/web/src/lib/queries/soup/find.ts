import type {
  ListFindHit,
  ListFindPager,
  ListFindSnapshot,
} from '@app/components/list/find/list-find-matches';
import type { EntityData } from '@entity';
import {
  type GraphqlEntityFilterAst,
  type GroupedSoupContinuationInput,
  type GroupedSoupInitialInput,
  type SoupContinuationInput,
  type SoupInitialInput,
  SoupItemFieldsFragmentDoc,
  type SoupItemStampFieldsFragment,
} from '@service-storage/graphql/generated/graphql';
import type { GraphqlSoupItem } from '@service-storage/graphql-soup';
import { match } from 'ts-pattern';
import {
  readRecordsByKeys,
  selectRecords,
} from '../../graphql-cache/exchange/record-selection';
import type { CacheHost } from '../../graphql-cache/host/types';
import { NO_DEFAULT_KINDS, selectsNothing } from './graphql/entity-input';
import { isLocallySortable } from './graphql/reconciliation';
import type { SoupItemsInput } from './items';

/**
 * Cmd+F in a Soup list: the rows of the list's own query whose shown text
 * contains the term, in list order, read a page at a time without touching
 * the list.
 *
 * The match set is the list's exact filters, sort and grouping, and "shown
 * text contains the term". The on-device cache evaluates it when it serves
 * the list: it lists the query's rows in order, a window at a time, and the
 * shown text is matched over their records. Otherwise Soup over GraphQL
 * evaluates it, with each kind's text predicate added to its filter. Never
 * the search service, which approximates the filters and orders by its own
 * relevance.
 *
 * Reads use their own requests (never the list's query or its keys), so the
 * list is never refetched or invalidated. A pager reads its first page when
 * asked and each later page only when asked again (a step near the end of
 * the matches): nothing drains the pages on its own.
 */

/** Matches a page of the server read asks for. */
export const SOUP_FIND_PAGE_SIZE = 100;
/** Rows the cache reads at a time. */
const CACHE_WINDOW = 500;
/**
 * Windows one cache page reads at most while it looks for a page of
 * matches; the next step reads on from where it stopped.
 */
const CACHE_WINDOWS_PER_PAGE = 4;
/**
 * The shortest term the server reads: a substring predicate on a shorter one
 * has no trigram to use and scans every row the list's filters allow, so one
 * or two characters match the loaded or cached rows only.
 */
const MIN_SERVER_TERM_LENGTH = 3;
/** The longest subject an email subject predicate takes. */
const MAX_SUBJECT_CHARS = 200;

const DEFAULT_KIND_FIELDS = Object.keys(NO_DEFAULT_KINDS) as Array<
  keyof typeof NO_DEFAULT_KINDS
>;

/** Kinds a list lists only when its filters name them. */
const OPT_IN_KIND_FIELDS = [
  'initiativeFilter',
  'crmContactFilter',
  'agentSessionFilter',
  'databaseFilter',
  'databaseRowFilter',
  'formFilter',
] as const satisfies readonly (keyof GraphqlEntityFilterAst)[];

type KindField =
  | (typeof DEFAULT_KIND_FIELDS)[number]
  | (typeof OPT_IN_KIND_FIELDS)[number];

/** A literal expression over a kind's literals. */
type LiteralExpr = { literal: Record<string, unknown> };

/**
 * The "shown text contains" predicate of each kind that has one in Soup's
 * filter language. The row shows a document's, task's or project's name, an
 * email thread's subject, and a company's name and domains or a contact's
 * name and email, which is what each predicate matches.
 */
const TEXT_PREDICATES: Partial<
  Record<KindField, (term: string) => LiteralExpr | undefined>
> = {
  documentFilter: (term) => ({ literal: { nameContains: term } }),
  initiativeFilter: (term) => ({ literal: { nameContains: term } }),
  crmCompanyFilter: (term) => ({ literal: { search: term } }),
  crmContactFilter: (term) => ({ literal: { search: term } }),
  emailFilter: (term) =>
    term.length <= MAX_SUBJECT_CHARS
      ? { literal: { subject: term } }
      : undefined,
};

/** The kind a filter field selects, as a find names it: `chat`, `project`. */
const kindName = (field: KindField) => field.replace(/Filter$/, '');

const and = (left: unknown, right: unknown) => ({ and: { left, right } });

/** Whether the list lists rows of a kind. */
function listsKind(filters: GraphqlEntityFilterAst, field: KindField) {
  const own = filters[field];
  const defaultKind = (DEFAULT_KIND_FIELDS as readonly string[]).includes(
    field
  );
  if (own == null) return defaultKind;
  return !selectsNothing(own);
}

/** Leaves a kind out of the find's request. */
function excludeKind(filters: GraphqlEntityFilterAst, field: KindField) {
  if (field in NO_DEFAULT_KINDS) {
    const kind = field as keyof typeof NO_DEFAULT_KINDS;
    Object.assign(filters, { [kind]: NO_DEFAULT_KINDS[kind] });
    // Pull requests refine the foreign entity filter; they go with it.
    if (kind === 'foreignEntityFilter') delete filters.githubPullRequestFilter;
    return;
  }
  delete filters[field];
}

/** A kind's filter with the text predicate added to it. */
function withPredicate(own: unknown, predicate: LiteralExpr, email: boolean) {
  if (email) {
    const ast = (own ?? {}) as { tree?: unknown };
    return {
      ...ast,
      tree: ast.tree == null ? predicate : and(ast.tree, predicate),
    };
  }
  return own == null ? predicate : and(own, predicate);
}

/**
 * Kinds a sort takes no filter for at all: the touched-by-me feed folds
 * channels and email in their own domains' queries and refuses a request
 * that filters either (`SoupErr::TouchedUnsupportedFilter`).
 */
const UNFILTERABLE_KINDS: Partial<
  Record<NonNullable<SoupInitialInput['sortMethod']>, readonly KindField[]>
> = {
  TOUCHED_BY_ME: ['channelFilter', 'emailFilter'],
};

/**
 * The list's filters with each listed kind's text predicate added. A listed
 * kind with no predicate is left out of the request and named in
 * `loadedOnlyKinds`: its matches come from the loaded rows only. A kind the
 * sort takes no filter for keeps the list's own (none): its rows come back
 * unmatched and are matched by shown text here. Undefined when no
 * listed kind is read.
 */
export function soupFindFilters(
  filters: GraphqlEntityFilterAst,
  term: string,
  sortMethod?: SoupInitialInput['sortMethod']
):
  | {
      filters: GraphqlEntityFilterAst;
      loadedOnlyKinds: string[];
    }
  | undefined {
  const next: GraphqlEntityFilterAst = { ...filters };
  const loadedOnlyKinds: string[] = [];
  const unfilterable = (sortMethod && UNFILTERABLE_KINDS[sortMethod]) ?? [];
  let covered = false;

  for (const field of [...DEFAULT_KIND_FIELDS, ...OPT_IN_KIND_FIELDS]) {
    if (!listsKind(filters, field)) continue;
    if (unfilterable.includes(field)) {
      covered = true;
      continue;
    }
    const predicate = TEXT_PREDICATES[field]?.(term);
    if (!predicate) {
      excludeKind(next, field);
      loadedOnlyKinds.push(kindName(field));
      continue;
    }
    covered = true;
    Object.assign(next, {
      [field]: withPredicate(
        filters[field],
        predicate,
        field === 'emailFilter'
      ),
    });
  }

  return covered ? { filters: next, loadedOnlyKinds } : undefined;
}

const isGrouped = (input: SoupItemsInput): input is GroupedSoupInitialInput =>
  'groupBy' in input;

/** One page of a flat read. */
type FlatPage = {
  items: GraphqlSoupItem[];
  nextCursor: string | null;
  /** The page's touched and notified stamps, which some lists filter by. */
  stamps?: readonly SoupItemStampFieldsFragment[];
};
/** One bin of a grouped read. */
type GroupBin = {
  key: string;
  items: GraphqlSoupItem[];
  nextCursor: string | null;
};

/** The reads a find makes; tests pass their own. */
export type SoupFindPorts = {
  cacheHost: () =>
    | Pick<CacheHost, 'entityFilter' | 'readRecordsByKeys'>
    | undefined;
  fetchFlat: (
    input:
      | { initial: SoupInitialInput }
      | { continuation: SoupContinuationInput },
    signal: AbortSignal
  ) => Promise<FlatPage>;
  fetchGrouped: (
    input:
      | { initial: GroupedSoupInitialInput }
      | { continuation: GroupedSoupContinuationInput },
    signal: AbortSignal
  ) => Promise<GroupBin[]>;
  /** The row a list renders for a record, or undefined for none. */
  entityOf: (
    record: GraphqlSoupItem,
    context: {
      emailView: SoupInitialInput['emailView'];
      stamp?: SoupItemStampFieldsFragment;
    }
  ) => EntityData | undefined;
};

const itemSelection = selectRecords(SoupItemFieldsFragmentDoc);

/** A Soup list's own query, as Cmd+F reads it. */
export type SoupFindQuery = {
  input: SoupItemsInput;
  /** Whether the list shows a row (its client filters beyond the input). */
  shows: (entity: EntityData) => boolean;
};

export type CreateSoupFindPagerOptions = {
  /** The list's own Soup input. */
  input: SoupItemsInput;
  /** The lower-cased term. */
  term: string;
  /**
   * Whether the list shows this row (its client filters) and its shown text
   * contains the term.
   */
  matches: (entity: EntityData) => boolean;
  ports: SoupFindPorts;
};

const entityOf = (
  ports: SoupFindPorts,
  record: GraphqlSoupItem,
  input: SoupItemsInput,
  stamp?: SoupItemStampFieldsFragment
) =>
  ports.entityOf(record, {
    emailView: isGrouped(input) ? undefined : input.emailView,
    stamp,
  });

/** The hits a page added, deduplicated against those read before. */
type Collected = { hits: ListFindHit[]; seen: ReadonlySet<string> };

const collect = (
  before: Collected,
  entities: readonly (EntityData | undefined)[],
  matches: (entity: EntityData) => boolean,
  group?: string
): Collected => {
  const seen = new Set(before.seen);
  const hits = [...before.hits];
  for (const entity of entities) {
    if (!entity || seen.has(entity.id) || !matches(entity)) continue;
    seen.add(entity.id);
    hits.push({ key: entity.id, group });
  }
  return { hits, seen };
};

const NOTHING: Collected = { hits: [], seen: new Set() };

/** Where a pager has read to; replaced, never changed, as each page lands. */
type PagerState =
  | { readonly mode: 'start' }
  /** The list can't be read beyond its loaded rows for this term. */
  | { readonly mode: 'none' }
  | {
      readonly mode: 'cache';
      readonly found: Collected;
      /** Rows of the list read so far. */
      readonly offset: number;
      readonly done: boolean;
    }
  | {
      readonly mode: 'flat';
      readonly found: Collected;
      readonly cursor: string | null;
      readonly loadedOnlyKinds: readonly string[];
    }
  | {
      readonly mode: 'grouped';
      readonly bins: readonly {
        readonly key: string;
        readonly found: Collected;
        readonly cursor: string | null;
      }[];
      readonly loadedOnlyKinds: readonly string[];
    };

const snapshotOf = (state: PagerState): ListFindSnapshot | undefined =>
  match(state)
    .with({ mode: 'start' }, { mode: 'none' }, () => undefined)
    .with({ mode: 'cache' }, (cache) => ({
      hits: cache.found.hits,
      hasMore: !cache.done,
      source: 'local' as const,
      loadedOnlyKinds: [],
    }))
    .with({ mode: 'flat' }, (flat) => ({
      hits: flat.found.hits,
      hasMore: flat.cursor !== null,
      source: 'server' as const,
      loadedOnlyKinds: flat.loadedOnlyKinds,
    }))
    .with({ mode: 'grouped' }, (grouped) => ({
      hits: grouped.bins.flatMap((bin) => bin.found.hits),
      hasMore: grouped.bins.some((bin) => bin.cursor !== null),
      source: 'server' as const,
      loadedOnlyKinds: grouped.loadedOnlyKinds,
    }))
    .exhaustive(() => undefined);

/**
 * The pages of one term over a Soup list's own query: from the cache, a
 * window of rows at a time, when it evaluates the whole query; otherwise from
 * the server, one page of matches at a time. Each `next` reads one page; an
 * aborted read leaves the pager where it was.
 */
export function createSoupFindPager(
  options: CreateSoupFindPagerOptions
): ListFindPager {
  let state: PagerState = { mode: 'start' };

  const next = async (signal: AbortSignal) => {
    const read = await readPage(options, state, signal);
    if (signal.aborted) return snapshotOf(state);
    state = read;
    return snapshotOf(state);
  };

  return { snapshot: () => snapshotOf(state), next };
}

async function readPage(
  options: CreateSoupFindPagerOptions,
  state: PagerState,
  signal: AbortSignal
): Promise<PagerState> {
  return await match(state)
    .with({ mode: 'start' }, async () => {
      const cached = await readCacheWindows(options, NOTHING, 0, signal);
      if (cached) return cached;
      if (options.term.length < MIN_SERVER_TERM_LENGTH) {
        return { mode: 'none' } as const;
      }
      return await readFirstServerPage(options, signal);
    })
    .with({ mode: 'none' }, async (none) => none)
    .with({ mode: 'cache' }, async (cache) => {
      if (cache.done) return cache;
      const read = await readCacheWindows(
        options,
        cache.found,
        cache.offset,
        signal
      );
      // The cache stopped evaluating the list (it changed generation): keep
      // what was read and read no further.
      return read ?? { ...cache, done: true };
    })
    .with({ mode: 'flat' }, async (flat) => {
      if (flat.cursor === null) return flat;
      const { input } = options;
      if (isGrouped(input)) return flat;
      const page = await options.ports.fetchFlat(
        {
          continuation: {
            cursor: flat.cursor,
            emailView: input.emailView,
            sortDirection: input.sortDirection,
            timeZone: input.timeZone,
            channelReads: input.channelReads,
            expand: true,
          },
        },
        signal
      );
      return {
        ...flat,
        found: collectFlatPage(options, flat.found, page),
        cursor: page.nextCursor,
      };
    })
    .with({ mode: 'grouped' }, async (grouped) => {
      const { input } = options;
      const index = grouped.bins.findIndex((bin) => bin.cursor !== null);
      const bin = grouped.bins[index];
      if (!bin?.cursor || !isGrouped(input)) return grouped;
      const [page] = await options.ports.fetchGrouped(
        {
          continuation: {
            cursor: bin.cursor,
            groupKey: bin.key,
            groupBy: input.groupBy,
            timeZone: input.timeZone,
          },
        },
        signal
      );
      const bins = [...grouped.bins];
      bins[index] = {
        key: bin.key,
        found: collect(
          bin.found,
          (page?.items ?? []).map((item) =>
            entityOf(options.ports, item, input)
          ),
          options.matches,
          bin.key
        ),
        cursor: page?.nextCursor ?? null,
      };
      return { ...grouped, bins };
    })
    .exhaustive(async () => state);
}

const collectFlatPage = (
  options: CreateSoupFindPagerOptions,
  before: Collected,
  page: FlatPage
): Collected => {
  const stampByKey = new Map(
    (page.stamps ?? []).map((stamp) => [
      `${stamp.entityTypename}:${stamp.entityId}`,
      stamp,
    ])
  );
  const entities = page.items.map((item) =>
    entityOf(
      options.ports,
      item,
      options.input,
      stampByKey.get(`${item.__typename}:${item.id}`)
    )
  );
  return collect(before, entities, options.matches);
};

/**
 * The cache's next rows of the list, a window at a time from `offset`, until
 * a page of matches is found, the list ends, or the page's windows run out.
 * Undefined when the cache doesn't evaluate the list's whole query: a
 * grouped list, Mail's views, or a sort the cache can't order by.
 */
async function readCacheWindows(
  options: CreateSoupFindPagerOptions,
  found: Collected,
  offset: number,
  signal: AbortSignal
): Promise<PagerState | undefined> {
  const { input, ports } = options;
  const host = ports.cacheHost();
  if (!host || isGrouped(input) || input.emailView) return undefined;
  const sortMethod = input.sortMethod;
  if (!isLocallySortable(sortMethod)) return undefined;

  let collected = found;
  let read = offset;
  const wanted = found.hits.length + SOUP_FIND_PAGE_SIZE;
  for (let window = 0; window < CACHE_WINDOWS_PER_PAGE; window += 1) {
    // The engine evaluates exactly from the top of the list; a window is the
    // keys past the rows already read.
    const page = await host.entityFilter({
      filters: input.filters ?? {},
      sortMethod,
      sortDirection: input.sortDirection ?? 'DESC',
      limit: read + CACHE_WINDOW,
    });
    if (page.kind !== 'complete') return undefined;
    const keys = page.keys.slice(read, read + CACHE_WINDOW);
    const done = page.keys.length < read + CACHE_WINDOW;
    if (keys.length > 0) {
      const chunk = await readRecordsByKeys(host, itemSelection, keys);
      const byKey = new Map(chunk.records.map((row) => [row.recordKey, row]));
      const entities = keys.map((key) => {
        const record = byKey.get(key)?.record;
        return record && entityOf(ports, record, input);
      });
      collected = collect(collected, entities, options.matches);
    }
    read += keys.length;
    if (done || collected.hits.length >= wanted || signal.aborted) {
      return { mode: 'cache', found: collected, offset: read, done };
    }
  }
  return { mode: 'cache', found: collected, offset: read, done: false };
}

/** The server's first page: the list's query with each kind's predicate. */
async function readFirstServerPage(
  options: CreateSoupFindPagerOptions,
  signal: AbortSignal
): Promise<PagerState> {
  const { input, ports } = options;
  const find = soupFindFilters(
    input.filters ?? {},
    options.term,
    input.sortMethod
  );
  if (!find) return { mode: 'none' };

  if (isGrouped(input)) {
    const bins = await ports.fetchGrouped(
      {
        initial: {
          ...input,
          filters: find.filters,
          limit: SOUP_FIND_PAGE_SIZE,
        },
      },
      signal
    );
    return {
      mode: 'grouped',
      loadedOnlyKinds: find.loadedOnlyKinds,
      bins: bins.map((bin) => ({
        key: bin.key,
        cursor: bin.nextCursor,
        found: collect(
          NOTHING,
          bin.items.map((item) => entityOf(ports, item, input)),
          options.matches,
          bin.key
        ),
      })),
    };
  }

  const page = await ports.fetchFlat(
    {
      initial: {
        ...input,
        filters: find.filters,
        limit: SOUP_FIND_PAGE_SIZE,
        expand: true,
      },
    },
    signal
  );
  return {
    mode: 'flat',
    loadedOnlyKinds: find.loadedOnlyKinds,
    found: collectFlatPage(options, NOTHING, page),
    cursor: page.nextCursor,
  };
}
