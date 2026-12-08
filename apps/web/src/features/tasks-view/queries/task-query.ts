import {
  compileGraphqlFacets,
  type FacetFilterTrees,
  type FacetSelection,
  type FacetTree,
  graphqlFiltersFromFacetTrees,
  joinFacetTrees,
  NIL_UUID,
  type SortSelection,
  type Target,
} from '@app/features/soup';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import {
  joinTrees,
  literalTree,
  notTree,
} from '@queries/soup/graphql/filter-ast';
import { graphqlGroupByInput } from '@queries/soup/grouped/group-by-input';
import type { GroupByField } from '@queries/soup/grouped/types';
import type { SoupItemsInput } from '@queries/soup/items';
import type {
  GraphqlCrmAssociation,
  GraphqlDocumentLiteral,
  GraphqlEntityFilterAst,
  GraphqlFilterPropertiesLiteral,
  SoupInitialInput,
} from '@service-storage/graphql/generated/graphql';
import { match } from 'ts-pattern';
import {
  isTaskDateSort,
  searchKeepsTaskSort,
  taskPropertySort,
  taskSortDirection,
} from '../constants';
import type {
  DateBucketBoundaries,
  TaskDatePredicate,
} from '../core/task-due-date';
import {
  EMPTY_TASK_FACET_CONTEXT,
  TASK_FACETS,
  type TaskFacetContext,
} from '../filters/task-facets';
import type {
  TaskCrmScope,
  TaskGroupBy,
  TaskReferenceScope,
  TaskSortId,
  TaskTab,
} from '../types';

export const taskGroupByField = (
  groupBy: TaskGroupBy,
  calendar?: DateBucketBoundaries
): GroupByField | undefined => {
  switch (groupBy) {
    case 'none':
      return undefined;
    case 'date':
      return { type: 'date' };
    case 'due_date':
    case 'start_date': {
      if (!calendar)
        throw new Error('Date grouping requires date-bucket boundaries');
      const start = groupBy === 'start_date';
      return {
        type: 'property',
        propertyDefinitionId: start
          ? SYSTEM_PROPERTY_IDS.START_DATE
          : SYSTEM_PROPERTY_IDS.DUE_DATE,
        bucketing: {
          type: 'date_ranges',
          ranges: [
            {
              key: start ? 'started' : 'overdue',
              start: null,
              end: calendar.boundaries.today,
            },
            {
              key: 'today',
              start: calendar.boundaries.today,
              end: calendar.boundaries.tomorrow,
            },
            {
              key: 'tomorrow',
              start: calendar.boundaries.tomorrow,
              end: calendar.boundaries.day_two,
            },
            {
              key: 'next_7_days',
              start: calendar.boundaries.day_two,
              end: calendar.boundaries.day_eight,
            },
            { key: 'later', start: calendar.boundaries.day_eight, end: null },
          ],
          missingValueBucketKey: start ? 'no_start_date' : 'no_due_date',
        },
      };
    }
    case 'project':
      return { type: 'project' };
    case 'status':
      return {
        type: 'property',
        propertyDefinitionId: SYSTEM_PROPERTY_IDS.STATUS,
      };
    case 'priority':
      return {
        type: 'property',
        propertyDefinitionId: SYSTEM_PROPERTY_IDS.PRIORITY,
      };
    case 'assignee':
      return {
        type: 'property',
        propertyDefinitionId: SYSTEM_PROPERTY_IDS.ASSIGNEES,
      };
  }
};

export type BuildTaskQueryOptions = {
  tab: TaskTab;
  userId: string | undefined;
  facets: FacetSelection;
  facetContext?: TaskFacetContext;
  groupBy: TaskGroupBy;
  sort: SortSelection<TaskSortId>[];
  dueDate?: TaskDatePredicate;
  startDate?: TaskDatePredicate;
  calendar?: DateBucketBoundaries;
  /**
   * The viewer's zone, sent while whole days are on so the server reads a
   * date without a time held at 00:00 UTC as that day there.
   */
  timeZone?: string;
  searching?: boolean;
  /** Only tasks whose property references this entity. */
  reference?: TaskReferenceScope;
  /** Only tasks associated with this CRM record, resolved by the server. */
  crm?: TaskCrmScope;
  /** Only tasks whose name contains this text, case-insensitively. */
  nameContains?: string;
  /** Board Project columns use explicit property grouping for column editing. */
  board?: boolean;
};

const SORT_DIRECTIONS = { asc: 'ASC', desc: 'DESC' } as const;

type TaskSoupSort = Pick<
  SoupInitialInput,
  'sortMethod' | 'sortPropertyDefinitionId' | 'sortDirection'
>;

/** The Soup sort method a task sort reads with. */
export function taskSoupSortMethod(
  sort: TaskSortId
): NonNullable<TaskSoupSort['sortMethod']> {
  return match(sort)
    .with('updated_at', () => 'UPDATED_AT' as const)
    .with('created_at', () => 'CREATED_AT' as const)
    .with('viewed_at', () => 'VIEWED_AT' as const)
    .with('title', () => 'NAME' as const)
    .otherwise(() => 'PROPERTY' as const);
}

/** The page order a task list asks for. */
function taskSoupSort(options: BuildTaskQueryOptions): TaskSoupSort {
  const primarySort = options.sort[0];
  const requestedSort = primarySort?.id ?? 'updated_at';
  const featureSort =
    (options.searching || options.nameContains) &&
    !searchKeepsTaskSort(requestedSort)
      ? 'updated_at'
      : requestedSort;
  const propertySort = taskPropertySort(featureSort);
  let sortDirection = SORT_DIRECTIONS[taskSortDirection(featureSort)];
  if (
    primarySort?.reversed &&
    featureSort === requestedSort &&
    !isTaskDateSort(featureSort)
  ) {
    sortDirection = sortDirection === 'ASC' ? 'DESC' : 'ASC';
  }
  return {
    sortMethod: taskSoupSortMethod(featureSort),
    sortPropertyDefinitionId: propertySort?.propertyDefinitionId,
    sortDirection,
  };
}

/** The grouping a task list asks for, or none for a flat list. */
function taskSoupGroupBy(
  options: BuildTaskQueryOptions
): GroupByField | undefined {
  return options.board && options.groupBy === 'project'
    ? {
        type: 'property',
        propertyDefinitionId: SYSTEM_PROPERTY_IDS.PROJECT,
      }
    : taskGroupByField(options.groupBy, options.calendar);
}

/** The Soup input of a task list read flat, whatever its grouping. */
export function buildFlatTaskSoupInput(
  options: BuildTaskQueryOptions
): SoupInitialInput {
  const { sortMethod, sortPropertyDefinitionId, sortDirection } =
    taskSoupSort(options);
  return {
    limit: 100,
    expand: true,
    sortMethod,
    sortPropertyDefinitionId,
    sortDirection,
    filters: buildTaskSoupFilters(options),
    ...(options.timeZone && { timeZone: options.timeZone }),
  };
}

/**
 * The Soup input of a task list: grouped when the list groups its rows,
 * flat otherwise.
 */
export function buildTaskSoupInput(
  options: BuildTaskQueryOptions
): SoupItemsInput {
  const groupBy = taskSoupGroupBy(options);
  if (!groupBy) return buildFlatTaskSoupInput(options);
  const { sortMethod, sortPropertyDefinitionId, sortDirection } =
    taskSoupSort(options);
  return {
    groupBy: graphqlGroupByInput(groupBy),
    limit: 100,
    sortMethod,
    sortPropertyDefinitionId,
    sortDirection,
    filters: buildTaskSoupFilters(options),
    ...(options.timeZone && { timeZone: options.timeZone }),
  };
}

type DocumentTree = FacetTree<'df'>;
type PropertyTree = FacetTree<'propf'>;

/** Joins trees left to right, `(a & b) & c`. */
const andAll = <T extends Target>(
  trees: FacetTree<T>[]
): FacetTree<T> | undefined =>
  trees.length
    ? trees.reduce((left, right) => joinFacetTrees<T>('and', left, right))
    : undefined;

const entityPropertyTree = (
  definitionId: string,
  entityId: string
): PropertyTree =>
  literalTree({
    propertyDefinitionId: definitionId,
    value: { entityRef: entityId },
  });

/** The task documents a tab lists. */
const documentScopeTree = (
  tab: TaskTab,
  userId: string | undefined
): DocumentTree => {
  const task = literalTree<GraphqlDocumentLiteral>({ subType: 'TASK' });
  if ((tab === 'my-tasks' || tab === 'created-by-me') && !userId) {
    return literalTree({ id: NIL_UUID });
  }
  if (tab === 'created-by-me' && userId) {
    return joinTrees('and', task, literalTree({ owner: userId }));
  }

  return task;
};

/** The property predicates a task list applies. */
const propertyScopeTree = (
  tab: TaskTab,
  userId: string | undefined,
  compiledFacets: PropertyTree | undefined,
  reference: TaskReferenceScope | undefined,
  dates: { dueDate?: TaskDatePredicate; startDate?: TaskDatePredicate }
): PropertyTree | undefined => {
  const groups: PropertyTree[] = [];
  if (compiledFacets) groups.push(compiledFacets);
  const dateScope = (definitionId: string, predicate?: TaskDatePredicate) => {
    if (!predicate) return;
    const range = 'dateRange' in predicate ? predicate.dateRange : {};
    const value = literalTree<GraphqlFilterPropertiesLiteral>({
      propertyDefinitionId: definitionId,
      entityType: 'TASK',
      value: { dateRange: { start: range.start, end: range.end } },
    });
    groups.push(
      'hasDate' in predicate && !predicate.hasDate ? notTree(value) : value
    );
  };
  dateScope(SYSTEM_PROPERTY_IDS.DUE_DATE, dates.dueDate);
  dateScope(SYSTEM_PROPERTY_IDS.START_DATE, dates.startDate);

  if (tab === 'my-tasks' && userId) {
    groups.push(entityPropertyTree(SYSTEM_PROPERTY_IDS.ASSIGNEES, userId));
  }
  if (reference) {
    groups.push(
      entityPropertyTree(reference.propertyDefinitionId, reference.entityId)
    );
  }

  return andAll<'propf'>(groups);
};

/** Every target but documents matches nothing. */
const NON_TASK_TARGET_TREES = {
  calf: literalTree({ id: NIL_UUID }),
  callf: literalTree({ callId: NIL_UUID }),
  ccf: literalTree({ id: NIL_UUID }),
  cf: literalTree({ chatId: NIL_UUID }),
  chanf: literalTree({ channelId: NIL_UUID }),
  cthf: literalTree({ threadId: NIL_UUID }),
  ef: literalTree({ threadId: NIL_UUID }),
  fef: literalTree({ id: NIL_UUID }),
  pf: literalTree({ projectIdSelf: NIL_UUID }),
} satisfies FacetFilterTrees;

/** The GraphQL CRM association naming the record. */
const taskGraphqlCrmAssociation = (crm: TaskCrmScope): GraphqlCrmAssociation =>
  match(crm)
    .with({ type: 'activity' }, () => ({ activity: true }))
    .with({ type: 'company' }, ({ id }) => ({ company: id }))
    .with({ type: 'contact' }, ({ id }) => ({ contact: id }))
    .exhaustive(() => {
      throw new Error('Unsupported CRM task scope');
    });

/**
 * The GraphQL `filters` input of a task list: its task, facet, property and
 * CRM predicates, for the flat and the grouped read alike.
 */
function buildTaskSoupFilters(
  options: BuildTaskQueryOptions
): GraphqlEntityFilterAst {
  const compiledFacets = compileGraphqlFacets(options.facets, TASK_FACETS, {
    ...(options.facetContext ?? EMPTY_TASK_FACET_CONTEXT),
    viewerId: options.userId,
  });
  const properties = propertyScopeTree(
    options.tab,
    options.userId,
    compiledFacets.propf,
    options.reference,
    { dueDate: options.dueDate, startDate: options.startDate }
  );
  const taskDocuments = documentScopeTree(options.tab, options.userId);
  const documents =
    andAll<'df'>(
      [
        taskDocuments,
        compiledFacets.df,
        options.nameContains
          ? literalTree<GraphqlDocumentLiteral>({
              nameContains: options.nameContains,
            })
          : undefined,
      ].filter((tree): tree is DocumentTree => tree !== undefined)
    ) ?? taskDocuments;

  const trees: FacetFilterTrees = { ...NON_TASK_TARGET_TREES, df: documents };
  if (properties) trees.propf = properties;

  return graphqlFiltersFromFacetTrees(trees, {
    crmAssociation: options.crm
      ? taskGraphqlCrmAssociation(options.crm)
      : undefined,
  });
}
