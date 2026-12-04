import type {
  ListFindHit,
  ListFindHydration,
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
import {
  readRecordsByKeys,
  selectRecords,
} from '../../graphql-cache/exchange/record-selection';
import type { CacheHost } from '../../graphql-cache/host/types';
import { NO_DEFAULT_KINDS, selectsNothing } from './graphql/entity-input';
import { isLocallySortable } from './graphql/reconciliation';
import type { SoupItemsInput } from './items';

/**
 * Cmd+F in a Soup list: every row of the list's own query whose shown text
 * contains the term, in list order, read without touching the list.
 *
 * The match set is the list's exact filters, sort and grouping, and "shown
 * text contains the term". The on-device cache evaluates it when it serves
 * the list: it lists the query's rows in order, and the shown text is
 * matched over its records. Otherwise Soup over GraphQL evaluates it, with
 * each kind's text predicate added to its filter. Never the search service,
 * which approximates the filters and orders by its own relevance.
 *
 * Reads use their own requests (never the list's query or its keys), so the
 * list is never refetched or invalidated.
 */

/** Rows the cache reads before handing a long list to the server. */
const CACHE_ROW_CAP = 3000;
/** Matches the server read collects before it stops (and says so). */
const SERVER_MATCH_CAP = 2000;
/**
 * The shortest term the server reads: a substring predicate on a shorter one
 * has no trigram to use and scans every row the list's filters allow, so one
 * or two characters match the loaded or cached rows only.
 */
const MIN_SERVER_TERM_LENGTH = 3;
/** Pages the server read takes before it stops (and says so). */
const SERVER_PAGE_CAP = 10;
/** A Soup page's largest size. */
const SERVER_PAGE_SIZE = 500;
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

export type ReadSoupFindOptions = {
  /** The list's own Soup input. */
  input: SoupItemsInput;
  /** The lower-cased term. */
  term: string;
  /**
   * Whether the list shows this row (its client filters) and its shown text
   * contains the term.
   */
  matches: (entity: EntityData) => boolean;
  signal: AbortSignal;
  ports: SoupFindPorts;
  /** Rows the cache listed, kept while the find stays open. */
  session?: SoupFindSession;
};

/**
 * What one open find keeps between terms: the cache's rows of the list's
 * query, so typing matches them in memory instead of reading them again.
 */
export type SoupFindSession = {
  rows: Map<string, Promise<EntityData[] | undefined>>;
};

/**
 * Reads every match of a Soup list: from the cache when it can evaluate the
 * list's whole query, otherwise from the server.
 */
export async function readSoupFindMatches(
  options: ReadSoupFindOptions
): Promise<ListFindHydration | undefined> {
  const { ports } = options;
  const local = await readFromCache(options, ports);
  if (local) return local;
  if (options.signal.aborted) return undefined;
  if (options.term.length < MIN_SERVER_TERM_LENGTH) return undefined;
  return await readFromServer(options, ports);
}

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

/**
 * The cache's answer when it evaluates the list's query exactly: every row
 * in list order, matched by shown text over its records. A grouped list,
 * Mail's views, a sort the cache can't order by, or a list longer than the
 * cap go to the server.
 */
async function readFromCache(
  options: ReadSoupFindOptions,
  ports: SoupFindPorts
): Promise<ListFindHydration | undefined> {
  const listKey = JSON.stringify(options.input);
  const session = options.session;
  let rows = session?.rows.get(listKey);
  if (!rows) {
    rows = readCachedRows(options.input, ports);
    // One list's rows at a time: a list that changed its query starts over.
    session?.rows.clear();
    session?.rows.set(listKey, rows);
  }
  let listed: EntityData[] | undefined;
  try {
    listed = await rows;
  } catch (error) {
    // A failed read is not kept: the next term asks the cache again.
    session?.rows.delete(listKey);
    throw error;
  }
  if (!listed || options.signal.aborted) return undefined;

  const hits = listed.flatMap((entity) =>
    options.matches(entity) ? [{ key: entity.id }] : []
  );
  return { hits, source: 'local', loadedOnlyKinds: [], truncated: false };
}

/**
 * Every row of the list in order, when the cache evaluates its whole query:
 * a grouped list, Mail's views, a sort the cache can't order by, or a list
 * longer than the cap go to the server. Read once per find session and list
 * query, then matched in memory as the term changes.
 */
async function readCachedRows(
  input: SoupItemsInput,
  ports: SoupFindPorts
): Promise<EntityData[] | undefined> {
  const host = ports.cacheHost();
  if (!host || isGrouped(input) || input.emailView) return undefined;
  const sortMethod = input.sortMethod;
  if (!isLocallySortable(sortMethod)) return undefined;

  const page = await host.entityFilter({
    filters: input.filters ?? {},
    sortMethod,
    sortDirection: input.sortDirection ?? 'DESC',
    limit: CACHE_ROW_CAP,
  });
  if (page.kind !== 'complete' || page.keys.length >= CACHE_ROW_CAP) {
    return undefined;
  }

  const rows: EntityData[] = [];
  for (let offset = 0; offset < page.keys.length; offset += 500) {
    const keys = page.keys.slice(offset, offset + 500);
    const chunk = await readRecordsByKeys(host, itemSelection, keys);
    const byKey = new Map(chunk.records.map((row) => [row.recordKey, row]));
    for (const key of keys) {
      const record = byKey.get(key)?.record;
      const entity = record && entityOf(ports, record, input);
      if (entity) rows.push(entity);
    }
  }
  return rows;
}

/**
 * The server's answer: the list's query with each kind's text predicate,
 * read page by page (bin by bin for a grouped list) up to the cap.
 */
async function readFromServer(
  options: ReadSoupFindOptions,
  ports: SoupFindPorts
): Promise<ListFindHydration | undefined> {
  const { input, signal } = options;
  const find = soupFindFilters(
    input.filters ?? {},
    options.term,
    input.sortMethod
  );
  if (!find) return undefined;
  // A read with unfiltered kinds pages through their rows; it stops at a
  // page cap and says it did.
  let pages = 0;
  const morePages = () => {
    pages += 1;
    return pages < SERVER_PAGE_CAP;
  };

  const hits: ListFindHit[] = [];
  const seen = new Set<string>();
  const collect = (
    items: GraphqlSoupItem[],
    group?: string,
    stamps: readonly SoupItemStampFieldsFragment[] = []
  ) => {
    const stampByKey = new Map(
      stamps.map((stamp) => [
        `${stamp.entityTypename}:${stamp.entityId}`,
        stamp,
      ])
    );
    for (const item of items) {
      const stamp = stampByKey.get(`${item.__typename}:${item.id}`);
      const entity = entityOf(ports, item, input, stamp);
      if (!entity || seen.has(entity.id) || !options.matches(entity)) continue;
      seen.add(entity.id);
      hits.push({ key: entity.id, group });
    }
  };
  const full = () => hits.length >= SERVER_MATCH_CAP;

  if (isGrouped(input)) {
    const initial = {
      ...input,
      filters: find.filters,
      limit: SERVER_PAGE_SIZE,
    };
    const bins = await ports.fetchGrouped({ initial }, signal);
    for (const bin of bins) {
      collect(bin.items, bin.key);
      let cursor = bin.nextCursor;
      while (cursor && !full() && morePages() && !signal.aborted) {
        const [next] = await ports.fetchGrouped(
          {
            continuation: {
              cursor,
              groupKey: bin.key,
              groupBy: input.groupBy,
              timeZone: input.timeZone,
            },
          },
          signal
        );
        if (!next) break;
        collect(next.items, bin.key);
        cursor = next.nextCursor;
      }
    }
    return {
      hits,
      source: 'server',
      loadedOnlyKinds: find.loadedOnlyKinds,
      truncated: full() || pages >= SERVER_PAGE_CAP,
    };
  }

  const initial: SoupInitialInput = {
    ...input,
    filters: find.filters,
    limit: SERVER_PAGE_SIZE,
    expand: true,
  };
  let page = await ports.fetchFlat({ initial }, signal);
  collect(page.items, undefined, page.stamps);
  while (page.nextCursor && !full() && morePages() && !signal.aborted) {
    page = await ports.fetchFlat(
      {
        continuation: {
          cursor: page.nextCursor,
          emailView: input.emailView,
          sortDirection: input.sortDirection,
          timeZone: input.timeZone,
          channelReads: input.channelReads,
          expand: true,
        },
      },
      signal
    );
    collect(page.items, undefined, page.stamps);
  }

  return {
    hits,
    source: 'server',
    loadedOnlyKinds: find.loadedOnlyKinds,
    truncated: full() || Boolean(page.nextCursor),
  };
}
