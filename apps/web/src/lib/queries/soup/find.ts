import type {
  ListFindHit,
  ListFindHydration,
} from '@app/components/list/find/list-find-matches';
import type { EntityData } from '@entity';
import {
  type GraphqlEntityFilterAst,
  GroupSoupDocument,
  type GroupedSoupContinuationInput,
  type GroupedSoupInitialInput,
  type SoupContinuationInput,
  type SoupInitialInput,
  SoupItemPreviewFieldsFragmentDoc,
  SoupPreviewPageDocument,
} from '@service-storage/graphql/generated/graphql';
import {
  type GraphqlSoupItem,
  getGraphqlSoupCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import { graphqlSoupProjectionSupported } from '@service-storage/graphql-soup-transport';
import {
  readRecordsByKeys,
  selectRecords,
} from '../../graphql-cache/exchange/record-selection';
import type { CacheHost } from '../../graphql-cache/host/types';
import { NO_DEFAULT_KINDS, selectsNothing } from './graphql/entity-input';
import { isLocallySortable } from './graphql/reconciliation';
import { graphqlSoupEntity } from './graphql/soup-entity';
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
 * The list's filters with each listed kind's text predicate added. A listed
 * kind with no predicate is left out of the request and named in
 * `loadedOnlyKinds`: its matches come from the loaded rows only. Undefined
 * when no listed kind has a predicate.
 */
export function soupFindFilters(
  filters: GraphqlEntityFilterAst,
  term: string
):
  | { filters: GraphqlEntityFilterAst; loadedOnlyKinds: string[] }
  | undefined {
  const next: GraphqlEntityFilterAst = { ...filters };
  const loadedOnlyKinds: string[] = [];
  let covered = false;

  for (const field of [...DEFAULT_KIND_FIELDS, ...OPT_IN_KIND_FIELDS]) {
    if (!listsKind(filters, field)) continue;
    const predicate = TEXT_PREDICATES[field]?.(term);
    if (!predicate) {
      excludeKind(next, field);
      loadedOnlyKinds.push(kindName(field));
      continue;
    }
    covered = true;
    Object.assign(next, {
      [field]: withPredicate(filters[field], predicate, field === 'emailFilter'),
    });
  }

  return covered ? { filters: next, loadedOnlyKinds } : undefined;
}

const isGrouped = (
  input: SoupItemsInput
): input is GroupedSoupInitialInput => 'groupBy' in input;

/** One page of a flat read. */
type FlatPage = { items: GraphqlSoupItem[]; nextCursor: string | null };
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
    input: { initial: SoupInitialInput } | { continuation: SoupContinuationInput },
    signal: AbortSignal
  ) => Promise<FlatPage>;
  fetchGrouped: (
    input:
      | { initial: GroupedSoupInitialInput }
      | { continuation: GroupedSoupContinuationInput },
    signal: AbortSignal
  ) => Promise<GroupBin[]>;
};

const previewSelection = selectRecords(SoupItemPreviewFieldsFragmentDoc);

// The find's own requests: network-only, so a cached page never stands in
// for the server's answer, and under their own inputs, so no list shares
// them.
const LIVE_PORTS: SoupFindPorts = {
  cacheHost: () =>
    graphqlSoupProjectionSupported() ? getGraphqlSoupCacheHost() : undefined,
  fetchFlat: async (input, signal) => {
    const result = await getGraphqlSoupClient()
      .query(
        SoupPreviewPageDocument,
        { input },
        { requestPolicy: 'network-only', fetchOptions: { signal } }
      )
      .toPromise();
    if (result.error) throw result.error;
    const soup = result.data?.user.soup;
    if (!soup) throw new Error('Soup find page returned no data');
    return { items: soup.items, nextCursor: soup.nextCursor };
  },
  fetchGrouped: async (input, signal) => {
    const result = await getGraphqlSoupClient()
      .query(
        GroupSoupDocument,
        { input },
        { requestPolicy: 'network-only', fetchOptions: { signal } }
      )
      .toPromise();
    if (result.error) throw result.error;
    const bins = result.data?.user.groupSoup.bins;
    if (!bins) throw new Error('Soup find group page returned no data');
    return bins.map((bin) => ({
      key: bin.key,
      items: bin.items,
      nextCursor: bin.nextCursor,
    }));
  },
};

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
  ports?: SoupFindPorts;
};

/**
 * Reads every match of a Soup list: from the cache when it can evaluate the
 * list's whole query, otherwise from the server.
 */
export async function readSoupFindMatches(
  options: ReadSoupFindOptions
): Promise<ListFindHydration | undefined> {
  const ports = options.ports ?? LIVE_PORTS;
  const local = await readFromCache(options, ports);
  if (local) return local;
  if (options.signal.aborted) return undefined;
  return await readFromServer(options, ports);
}

const entityOf = (record: GraphqlSoupItem, input: SoupItemsInput) =>
  graphqlSoupEntity(record, {
    emailView: isGrouped(input) ? undefined : input.emailView,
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
  const { input } = options;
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

  const hits: ListFindHit[] = [];
  for (let offset = 0; offset < page.keys.length; offset += 500) {
    if (options.signal.aborted) return undefined;
    const chunk = await readRecordsByKeys(
      host,
      previewSelection,
      page.keys.slice(offset, offset + 500)
    );
    const byKey = new Map(chunk.records.map((row) => [row.recordKey, row]));
    for (const key of page.keys.slice(offset, offset + 500)) {
      const record = byKey.get(key)?.record;
      const entity = record && entityOf(record, input);
      if (entity && options.matches(entity)) hits.push({ key: entity.id });
    }
  }

  return { hits, source: 'local', loadedOnlyKinds: [], truncated: false };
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
  const find = soupFindFilters(input.filters ?? {}, options.term);
  if (!find) return undefined;

  const hits: ListFindHit[] = [];
  const seen = new Set<string>();
  const collect = (items: GraphqlSoupItem[], group?: string) => {
    for (const item of items) {
      const entity = entityOf(item, input);
      if (!entity || seen.has(entity.id) || !options.matches(entity)) continue;
      seen.add(entity.id);
      hits.push({ key: entity.id, group });
    }
  };
  const full = () => hits.length >= SERVER_MATCH_CAP;

  if (isGrouped(input)) {
    const initial = { ...input, filters: find.filters, limit: SERVER_PAGE_SIZE };
    const bins = await ports.fetchGrouped({ initial }, signal);
    for (const bin of bins) {
      collect(bin.items, bin.key);
      let cursor = bin.nextCursor;
      while (cursor && !full() && !signal.aborted) {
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
      truncated: full(),
    };
  }

  const initial: SoupInitialInput = {
    ...input,
    filters: find.filters,
    limit: SERVER_PAGE_SIZE,
    expand: true,
  };
  let page = await ports.fetchFlat({ initial }, signal);
  collect(page.items);
  while (page.nextCursor && !full() && !signal.aborted) {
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
    collect(page.items);
  }

  return {
    hits,
    source: 'server',
    loadedOnlyKinds: find.loadedOnlyKinds,
    truncated: full() || Boolean(page.nextCursor),
  };
}
