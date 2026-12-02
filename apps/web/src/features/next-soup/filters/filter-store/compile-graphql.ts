import { notificationStatesForFilter } from '@notifications/notification-state';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import {
  type TaskStatusCategories,
  taskStatusIdsForCategory,
} from '@property/utils/task-status';
import {
  chainTrees,
  type FilterTree,
  fileAssociationExpr,
  type GraphqlTargetLiterals,
  graphqlTargetFilters,
  leafTree,
  literalTree,
  mapBoolean,
  mapCallStatus,
  mapChannelType,
  mapDocumentSubType,
  mapEmailShared,
  mapEmailView,
  mapString,
  notTree,
  unsupported,
} from '@queries/soup/graphql/filter-ast';
import { graphqlGroupByInput } from '@queries/soup/grouped/group-by-input';
import type { GroupByField } from '@queries/soup/grouped/types';
import { TaskStatusCategory } from '@service-properties/generated/schemas/taskStatusCategory';
import type {
  GraphqlDateLiteral,
  GraphqlDocumentLiteral,
  GraphqlEntityFilterAst,
  GraphqlFilterPropertiesLiteral,
  GraphqlSimpleSortMethod,
  GraphqlSortDirection,
  GroupedSoupInitialInput,
  SoupInitialInput,
  SoupInput,
} from '@service-storage/graphql/generated/graphql';
import { match } from 'ts-pattern';
import {
  type CompiledFieldName,
  type DateRangeFieldName,
  NIL_UUID,
  propertyEquals,
  type QueryTarget,
  queryStateFrom,
} from './compile';
import type {
  DateRangeFilter,
  DocumentFilterExpression,
  EmailView,
  FieldFilters,
  PropertyFilter,
  Query,
  QueryState,
} from './types';

/** The literal each target's GraphQL filter expression holds. */
type GraphqlLiterals = Omit<GraphqlTargetLiterals, 'ghprf'>;

/**
 * A compiled query before it is encoded: each target's filter as a tree, so
 * compiled queries can still be joined (`bothGraphqlFilterTrees`) before the
 * depth limit regroups them (`graphqlFiltersFromTrees`).
 */
export type GraphqlFilterTrees = {
  [T in QueryTarget]?: FilterTree<GraphqlLiterals[T]>;
} & { emailView?: EmailView };

/** Any target's literal. */
type GraphqlLiteral = GraphqlLiterals[QueryTarget];

/**
 * Each target's filters while a query compiles. The lists hold any target's
 * literal; `GRAPHQL_FIELD_CONFIG` and `GRAPHQL_DATE_RANGE_FIELDS` check each
 * field's literal against its own target.
 */
type GraphqlTreeLists = Record<QueryTarget, FilterTree<GraphqlLiteral>[]>;

/** `GraphqlFieldConfig` with the target and literal no longer correlated. */
type CompilingFieldConfig = {
  target: QueryTarget;
  value?: (value: unknown) => FilterTree<GraphqlLiteral>;
  unit?: GraphqlLiteral;
};

/**
 * How one field compiles: `value` builds the tree for one picked value and
 * checks it; `unit` is the literal an opt-in field sets when true.
 */
type GraphqlFieldConfig = {
  [T in QueryTarget]:
    | { target: T; value: (value: unknown) => FilterTree<GraphqlLiterals[T]> }
    | { target: T; unit: GraphqlLiterals[T] };
}[QueryTarget];

const GRAPHQL_NOTIFICATION_STATES = {
  unseen: 'UNSEEN',
  seen: 'SEEN',
  done: 'DONE',
} as const;

/** The notification states a seen/done filter value matches, ORed. */
function notificationTree(notification: 'seen' | 'done') {
  return (
    value: unknown
  ): FilterTree<{ notificationState: 'UNSEEN' | 'SEEN' | 'DONE' }> =>
    chainTrees(
      'or',
      notificationStatesForFilter(notification, value).map((state) =>
        literalTree({ notificationState: GRAPHQL_NOTIFICATION_STATES[state] })
      )
    );
}

function stringTree<K extends string>(key: K, field: string = key) {
  return (value: unknown) =>
    literalTree({ [key]: mapString(value, field) } as Record<K, string>);
}

function booleanTree<K extends string>(key: K, field: string = key) {
  return (value: unknown) =>
    literalTree({ [key]: mapBoolean(value, field) } as Record<K, boolean>);
}

/** Agent session literals take only strings, without a per-field reason. */
function agentSessionTree(key: 'id' | 'owner', restField: string) {
  return (value: unknown) =>
    typeof value === 'string'
      ? literalTree(key === 'id' ? { id: value } : { owner: value })
      : unsupported('unsupported agent session literal', restField);
}

/**
 * The GraphQL form of each field in `FIELD_CONFIG`, in the same order:
 * fields compile in this order, and their filters chain in it.
 */
const GRAPHQL_FIELD_CONFIG = {
  documentId: { target: 'df', value: stringTree('id') },
  fileType: { target: 'df', value: stringTree('fileType') },
  fileAssoc: {
    target: 'df',
    value: (value) => leafTree(fileAssociationExpr(value)),
  },
  subType: {
    target: 'df',
    value: (value) => literalTree({ subType: mapDocumentSubType(value) }),
  },
  projectId: { target: 'df', value: stringTree('projectId') },
  documentOwnerId: { target: 'df', value: stringTree('owner') },
  documentSeen: { target: 'df', value: notificationTree('seen') },
  documentDone: { target: 'df', value: notificationTree('done') },
  documentImportance: { target: 'df', value: booleanTree('importance') },
  isEmailAttachment: { target: 'df', value: booleanTree('isEmailAttachment') },
  calendarEventId: { target: 'calf', value: stringTree('id') },
  calendarEventSeen: { target: 'calf', value: notificationTree('seen') },
  calendarEventDone: { target: 'calf', value: notificationTree('done') },
  threadId: { target: 'ef', value: stringTree('threadId') },
  emailLinkId: { target: 'ef', value: stringTree('owner') },
  emailSeen: { target: 'ef', value: booleanTree('read') },
  emailDone: {
    target: 'ef',
    value: (value) => {
      if (typeof value !== 'boolean')
        throw new Error('Invalid mail done filter');
      return literalTree({ inboxVisible: !value });
    },
  },
  emailImportance: { target: 'ef', value: booleanTree('importance') },
  emailProjectId: { target: 'ef', value: stringTree('projectId') },
  emailSender: {
    target: 'ef',
    value: (value) =>
      typeof value === 'string'
        ? literalTree({ sender: { partial: value } })
        : unsupported('expected partial/complete/domain email value'),
  },
  emailShared: {
    target: 'ef',
    value: (value) => literalTree({ shared: mapEmailShared(value) }),
  },
  emailCalendarOnly: { target: 'ef', value: booleanTree('calendarOnly') },
  channelId: { target: 'chanf', value: stringTree('channelId') },
  channelType: {
    target: 'chanf',
    value: (value) => literalTree({ channelType: mapChannelType(value) }),
  },
  channelSeen: { target: 'chanf', value: notificationTree('seen') },
  channelDone: { target: 'chanf', value: notificationTree('done') },
  channelImportance: { target: 'chanf', value: booleanTree('importance') },
  channelIsParticipant: {
    target: 'chanf',
    value: booleanTree('isParticipant'),
  },
  channelSenderId: { target: 'chanf', value: stringTree('sender') },
  channelMessageThreadId: { target: 'chanf', value: stringTree('threadId') },
  channelThreadId: { target: 'cthf', value: stringTree('threadId') },
  channelThreadRootSenderId: {
    target: 'cthf',
    value: stringTree('rootSender'),
  },
  channelThreadParticipantId: {
    target: 'cthf',
    value: stringTree('participant'),
  },
  channelThreadSeen: { target: 'cthf', value: notificationTree('seen') },
  channelThreadDone: { target: 'cthf', value: notificationTree('done') },
  chatId: { target: 'cf', value: stringTree('chatId') },
  chatOwnerId: { target: 'cf', value: stringTree('owner') },
  chatProjectId: { target: 'cf', value: stringTree('projectId') },
  chatSeen: { target: 'cf', value: notificationTree('seen') },
  chatDone: { target: 'cf', value: notificationTree('done') },
  folderId: { target: 'pf', value: stringTree('projectId') },
  folderOwnerId: { target: 'pf', value: stringTree('owner') },
  folderSeen: { target: 'pf', value: notificationTree('seen') },
  folderDone: { target: 'pf', value: notificationTree('done') },
  initiativeSeen: { target: 'if', value: notificationTree('seen') },
  initiativeDone: { target: 'if', value: notificationTree('done') },
  callId: { target: 'callf', value: stringTree('callId') },
  callChannelId: { target: 'callf', value: stringTree('channelId') },
  callSpeakerId: { target: 'callf', value: stringTree('speaker') },
  callStatus: {
    target: 'callf',
    value: (value) => literalTree({ status: mapCallStatus(value) }),
  },
  callAttended: { target: 'callf', value: booleanTree('attended') },
  foreignEntityRecordId: { target: 'fef', value: stringTree('id') },
  foreignEntitySource: {
    target: 'fef',
    value: stringTree('foreignEntitySource'),
  },
  foreignEntitySeen: { target: 'fef', value: notificationTree('seen') },
  foreignEntityDone: { target: 'fef', value: notificationTree('done') },
  foreignEntityIncludesMe: { target: 'fef', unit: { includesMe: true } },
  crmCompanyId: { target: 'ccf', value: stringTree('id') },
  crmCompanyHidden: { target: 'ccf', value: booleanTree('hidden') },
  crmCompanySearch: { target: 'ccf', value: stringTree('search') },
  crmContactHidden: { target: 'crmf', value: booleanTree('hidden') },
  crmContactTeamId: { target: 'crmf', value: stringTree('teamId') },
  crmContactSearch: { target: 'crmf', value: stringTree('search') },
  agentSessionId: { target: 'asf', value: agentSessionTree('id', 'id') },
  agentSessionOwnerId: { target: 'asf', value: agentSessionTree('owner', 'o') },
  includeAgentSessions: { target: 'asf', unit: { include: true } },
} satisfies Record<CompiledFieldName, GraphqlFieldConfig>;

type GraphqlDateKey = 'createdAt' | 'updatedAt';

type GraphqlDateFilterLiteral =
  | { createdAt: GraphqlDateLiteral }
  | { updatedAt: GraphqlDateLiteral };

/** The GraphQL form of each field in `DATE_RANGE_FIELDS`, in the same order. */
const GRAPHQL_DATE_RANGE_FIELDS = {
  documentCreatedAt: { target: 'df', key: 'createdAt' },
  documentUpdatedAt: { target: 'df', key: 'updatedAt' },
  chatCreatedAt: { target: 'cf', key: 'createdAt' },
  chatUpdatedAt: { target: 'cf', key: 'updatedAt' },
  folderCreatedAt: { target: 'pf', key: 'createdAt' },
  folderUpdatedAt: { target: 'pf', key: 'updatedAt' },
  emailUpdatedAt: { target: 'ef', key: 'updatedAt' },
} satisfies Record<
  DateRangeFieldName,
  {
    // Targets whose literal takes both date keys.
    target: {
      [T in QueryTarget]: GraphqlDateFilterLiteral extends GraphqlLiterals[T]
        ? T
        : never;
    }[QueryTarget];
    key: GraphqlDateKey;
  }
>;

const emptyGraphqlTreeLists = (): GraphqlTreeLists => ({
  df: [],
  calf: [],
  ef: [],
  chanf: [],
  cthf: [],
  cf: [],
  pf: [],
  if: [],
  callf: [],
  fef: [],
  ccf: [],
  crmf: [],
  asf: [],
  propf: [],
});

function pushGraphqlFieldFilters(
  lists: GraphqlTreeLists,
  include: FieldFilters,
  exclude: FieldFilters,
  options: { onlyTarget?: QueryTarget } = {}
) {
  for (const [fieldName, config] of Object.entries(GRAPHQL_FIELD_CONFIG) as [
    CompiledFieldName,
    CompilingFieldConfig,
  ][]) {
    if (options.onlyTarget && config.target !== options.onlyTarget) continue;

    const includeVal = include[fieldName];
    const excludeVal = exclude[fieldName];

    const list = lists[config.target];
    const { value, unit } = config;
    if (!value) {
      if (unit === undefined) continue;
      if (includeVal === true) {
        list.push(literalTree(unit));
      } else if (excludeVal === true) {
        list.push(notTree(literalTree(unit)));
      }
      continue;
    }

    if (Array.isArray(includeVal) || Array.isArray(excludeVal)) {
      const includeVals = includeVal as unknown[] | undefined;
      const excludeVals = excludeVal as unknown[] | undefined;

      if (includeVals?.length) {
        list.push(chainTrees('or', includeVals.map(value)));
      }

      if (excludeVals?.length) {
        const filtered = includeVals?.length
          ? excludeVals.filter((v) => !includeVals.includes(v))
          : excludeVals;

        if (filtered.length > 0) {
          list.push(notTree(chainTrees('or', filtered.map(value))));
        }
      }
    } else if (includeVal !== undefined) {
      list.push(value(includeVal));
    } else if (excludeVal !== undefined) {
      list.push(notTree(value(excludeVal)));
    }
  }
}

function dateLiteral(
  name: 'gt' | 'gte' | 'lt' | 'lte',
  value: string
): GraphqlDateLiteral {
  return match(name)
    .with('gt', () => ({ gt: value }))
    .with('gte', () => ({ gte: value }))
    .with('lt', () => ({ lt: value }))
    .with('lte', () => ({ lte: value }))
    .exhaustive();
}

function dateBoundTrees(
  key: GraphqlDateKey,
  range: DateRangeFilter
): FilterTree<GraphqlDateFilterLiteral>[] {
  const bound = (
    name: 'gt' | 'gte' | 'lt' | 'lte',
    value: unknown
  ): FilterTree<GraphqlDateFilterLiteral> =>
    typeof value === 'string'
      ? literalTree<GraphqlDateFilterLiteral>(
          key === 'createdAt'
            ? { createdAt: dateLiteral(name, value) }
            : { updatedAt: dateLiteral(name, value) }
        )
      : unsupported('expected one of gt/gte/lt/lte date literal');
  const trees: FilterTree<GraphqlDateFilterLiteral>[] = [];
  if (range.gt) trees.push(bound('gt', range.gt));
  if (range.gte) trees.push(bound('gte', range.gte));
  if (range.lt) trees.push(bound('lt', range.lt));
  if (range.lte) trees.push(bound('lte', range.lte));
  return trees;
}

function pushGraphqlDateRangeFilters(
  lists: GraphqlTreeLists,
  include: FieldFilters,
  exclude: FieldFilters,
  options: { onlyTarget?: QueryTarget } = {}
) {
  for (const [fieldName, config] of Object.entries(
    GRAPHQL_DATE_RANGE_FIELDS
  ) as [
    DateRangeFieldName,
    (typeof GRAPHQL_DATE_RANGE_FIELDS)[DateRangeFieldName],
  ][]) {
    if (options.onlyTarget && config.target !== options.onlyTarget) continue;

    const includeVal = include[fieldName];
    const excludeVal = exclude[fieldName];

    if (includeVal) {
      for (const tree of dateBoundTrees(config.key, includeVal))
        lists[config.target].push(tree);
    }
    if (excludeVal) {
      const bounds = dateBoundTrees(config.key, excludeVal);
      if (bounds.length) {
        lists[config.target].push(notTree(chainTrees('and', bounds)));
      }
    }
  }
}

function propertyTree(
  property: PropertyFilter
): FilterTree<GraphqlFilterPropertiesLiteral> {
  const propertyDefinitionId = mapString(
    property.propertyId,
    'propertyDefinitionId'
  );
  if (typeof property.value !== 'string')
    unsupported('expected property value so, er, or dr');
  return literalTree({
    propertyDefinitionId,
    value:
      property.type === 'select'
        ? { selectOption: property.value }
        : { entityRef: property.value },
  });
}

function pushGraphqlPropertyFilters(
  lists: GraphqlTreeLists,
  state: QueryState
) {
  const groupByPropId = (props: PropertyFilter[]) => {
    const map = new Map<string, PropertyFilter[]>();
    for (const p of props) {
      const existing = map.get(p.propertyId);
      if (existing) {
        existing.push(p);
      } else {
        map.set(p.propertyId, [p]);
      }
    }
    return map;
  };

  const includeByPropId = groupByPropId(state.include.properties ?? []);
  const excludeByPropId = groupByPropId(state.exclude.properties ?? []);

  for (const propId of new Set([
    ...includeByPropId.keys(),
    ...excludeByPropId.keys(),
  ])) {
    const includeVals = includeByPropId.get(propId);
    const excludeVals = excludeByPropId.get(propId);

    if (includeVals?.length) {
      lists.propf.push(chainTrees('or', includeVals.map(propertyTree)));
    }

    if (excludeVals?.length) {
      const filtered = includeVals?.length
        ? excludeVals.filter(
            (ev) => !includeVals.some((iv) => propertyEquals(iv, ev))
          )
        : excludeVals;

      if (filtered.length > 0) {
        lists.propf.push(notTree(chainTrees('or', filtered.map(propertyTree))));
      }
    }
  }

  // Tags: one group across every selected tag.
  const includeTags = state.include.tagFilters ?? [];
  if (includeTags.length) {
    lists.propf.push(
      chainTrees(
        state.include.tagFilterMode === 'all' ? 'and' : 'or',
        includeTags.map(propertyTree)
      )
    );
  }
}

function pushTaskStatusCategoryFilters(
  lists: GraphqlTreeLists,
  state: QueryState,
  categories?: TaskStatusCategories
) {
  const intent = state.taskStatusCategories;
  if (!intent?.include?.length && !intent?.exclude?.length) return;
  const idsFor = (values: TaskStatusCategory[] = []) => {
    for (const value of values) {
      if (!Object.hasOwn(TaskStatusCategory, value))
        unsupported('unknown task status category');
    }
    return [
      ...new Set(
        values.flatMap((value) => taskStatusIdsForCategory(value, categories))
      ),
    ].sort();
  };
  const selected = idsFor(intent.include);
  const exact = (state.include.properties ?? [])
    .filter(
      (property) =>
        property.propertyId === SYSTEM_PROPERTY_IDS.STATUS &&
        property.type === 'select'
    )
    .map((property) => property.value);
  const excluded = idsFor(intent.exclude).filter(
    (id) => !selected.includes(id) && !exact.includes(id)
  );
  const tree = (id: string) =>
    propertyTree({
      propertyId: SYSTEM_PROPERTY_IDS.STATUS,
      type: 'select',
      value: id,
    });
  if (intent.include?.length) {
    lists.propf.push(
      chainTrees('or', (selected.length ? selected : [NIL_UUID]).map(tree))
    );
  }
  if (excluded.length)
    lists.propf.push(notTree(chainTrees('or', excluded.map(tree))));
  if (
    state.include.subType?.length !== 1 ||
    state.include.subType[0] !== 'task'
  ) {
    lists.df.push(literalTree({ subType: mapDocumentSubType('task') }));
  }
}

function compileGraphqlDocumentTree(
  expression: DocumentFilterExpression
): FilterTree<GraphqlDocumentLiteral> | undefined {
  if ('op' in expression) {
    if (expression.op === 'not') {
      const child = compileGraphqlDocumentTree(expression.clause);
      return child ? notTree(child) : undefined;
    }

    const clauses = expression.clauses
      .map(compileGraphqlDocumentTree)
      .filter((tree) => tree !== undefined);

    if (clauses.length === 0) return undefined;
    return chainTrees(expression.op, clauses);
  }

  const lists = emptyGraphqlTreeLists();
  const include = expression.include ?? {};
  const exclude = expression.exclude ?? {};
  pushGraphqlFieldFilters(lists, include, exclude, { onlyTarget: 'df' });
  pushGraphqlDateRangeFilters(lists, include, exclude, { onlyTarget: 'df' });
  // `onlyTarget: 'df'` leaves only document literals.
  return lists.df.length
    ? (chainTrees('and', lists.df) as FilterTree<GraphqlDocumentLiteral>)
    : undefined;
}

/**
 * A query state as GraphQL filter trees, one per target, with each value
 * checked against what its target can hold.
 */
export function compileGraphqlFilterTrees(
  state: QueryState,
  categories?: TaskStatusCategories
): GraphqlFilterTrees {
  const lists = emptyGraphqlTreeLists();

  pushGraphqlFieldFilters(lists, state.include, state.exclude);
  pushGraphqlPropertyFilters(lists, state);
  pushTaskStatusCategoryFilters(lists, state, categories);
  pushGraphqlDateRangeFilters(lists, state.include, state.exclude);

  for (const expression of state.documentWhere ?? []) {
    const tree = compileGraphqlDocumentTree(expression);
    if (tree) lists.df.push(tree);
  }

  const result: GraphqlFilterTrees = {};
  for (const target of Object.keys(lists) as QueryTarget[]) {
    if (lists[target].length > 0) joinInto(result, target, lists[target]);
  }

  // Calendar events and channel threads stay scoped out unless a filter
  // names them.
  if (
    !('calendarEventId' in state.include) &&
    !('calendarEventId' in state.exclude)
  ) {
    result.calf ??= literalTree({ id: NIL_UUID });
  }
  if (
    !('channelThreadId' in state.include) &&
    !('channelThreadId' in state.exclude)
  ) {
    result.cthf ??= literalTree({ threadId: NIL_UUID });
  }

  if (state.emailView) {
    result.emailView = state.emailView;
  }

  return result;
}

/**
 * Sets `target` to its filters ANDed. The lists are built per target from
 * `GRAPHQL_FIELD_CONFIG`, which ties each field's literal to its own target.
 */
function joinInto(
  trees: GraphqlFilterTrees,
  target: QueryTarget,
  list: readonly FilterTree<GraphqlLiteral>[]
) {
  (trees as Partial<Record<QueryTarget, FilterTree<GraphqlLiteral>>>)[target] =
    chainTrees('and', list);
}

/**
 * Two compiled queries' filters as one that keeps only what both keep, each
 * target's filters joined by AND.
 */
export function bothGraphqlFilterTrees(
  first: GraphqlFilterTrees,
  second: GraphqlFilterTrees
): GraphqlFilterTrees {
  const result: GraphqlFilterTrees = {};
  const targets = new Set([...Object.keys(first), ...Object.keys(second)]);
  targets.delete('emailView');
  for (const target of targets as Set<QueryTarget>) {
    const trees = [first[target], second[target]].filter(
      (tree) => tree !== undefined
    );
    if (trees.length > 0) joinInto(result, target, trees);
  }
  const emailView = first.emailView ?? second.emailView;
  if (emailView) result.emailView = emailView;
  return result;
}

/**
 * Encodes compiled filter trees as the GraphQL filters input, regrouping any
 * expression over the depth limit. Keys keep a fixed order, which live lists'
 * input keys depend on.
 */
export function graphqlFiltersFromTrees(
  trees: GraphqlFilterTrees
): GraphqlEntityFilterAst {
  return graphqlTargetFilters(trees);
}

/** A query state as the GraphQL Soup `filters` input. */
export function compileGraphqlFilters(
  state: QueryState,
  categories?: TaskStatusCategories
): GraphqlEntityFilterAst {
  return graphqlFiltersFromTrees(compileGraphqlFilterTrees(state, categories));
}

export type SoupInputOptions = {
  limit?: number;
  taskStatusCategories?: TaskStatusCategories;
  sort?: {
    method?: GraphqlSimpleSortMethod;
    direction?: GraphqlSortDirection;
    propertyDefinitionId?: string | number;
  };
};

/** The first page of a flat Soup list, with the server's input defaults. */
type SoupFirstPageInput = { initial: SoupInitialInput };

/** Sorts the server keyset-orders newest first, on flat lists only. */
const FEED_ORDER_SORTS: readonly (GraphqlSimpleSortMethod | undefined)[] = [
  'TOUCHED_BY_ME',
  'NOTIFIED_AT',
];

/**
 * The flat Soup input for compiled filter trees: limit, sort and email view
 * beside the encoded filters, keyed as live lists key their freshness.
 */
export function soupInputFromTrees(
  trees: GraphqlFilterTrees,
  { limit, sort = {} }: SoupInputOptions
): SoupFirstPageInput {
  if (FEED_ORDER_SORTS.includes(sort.method) && sort.direction === 'ASC')
    unsupported(`ascending sort_method ${sort.method}`);
  return {
    initial: {
      limit,
      expand: true,
      sortMethod: sort.method,
      sortPropertyDefinitionId: sort.propertyDefinitionId,
      sortDirection: sort.direction,
      emailView: mapEmailView(trees.emailView),
      filters: graphqlFiltersFromTrees(trees),
    },
  };
}

/** The flat Soup input for a filter-store query. */
export function soupInputFromQuery(
  query: Query,
  options: SoupInputOptions
): SoupFirstPageInput {
  return soupInputFromTrees(
    compileGraphqlFilterTrees(
      queryStateFrom(query),
      options.taskStatusCategories
    ),
    options
  );
}

/**
 * The grouped Soup input for compiled filter trees. Grouped Soup reads no
 * email view and no feed-ordered sort.
 */
export function groupedSoupInputFromTrees(
  trees: GraphqlFilterTrees,
  groupBy: GroupByField,
  { limit, sort = {} }: SoupInputOptions
): GroupedSoupInitialInput {
  if (FEED_ORDER_SORTS.includes(sort.method))
    unsupported(`grouped sort_method ${sort.method}`);
  if (trees.emailView !== undefined)
    unsupported('email views are not supported by grouped GraphQL Soup yet');
  return {
    groupBy: graphqlGroupByInput(groupBy),
    limit,
    sortMethod: sort.method,
    sortPropertyDefinitionId: sort.propertyDefinitionId,
    sortDirection: sort.direction,
    filters: graphqlFiltersFromTrees(trees),
  };
}

/**
 * The next page after `cursor`. The cursor does not carry the direction or
 * email view, so the continuation re-sends them.
 */
export function soupContinuationInput(
  initial: SoupInitialInput,
  cursor: string
): SoupInput {
  return {
    continuation: {
      cursor,
      expand: true,
      emailView: initial.emailView,
      sortDirection: initial.sortDirection,
    },
  };
}
