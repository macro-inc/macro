import {
  type BackendAstNode,
  combine,
  compileFacets,
  compileGraphqlFacets,
  type FacetFilterTrees,
  type FacetSelection,
  type FacetTree,
  graphqlFiltersFromFacetTrees,
  joinFacetTrees,
  literal,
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
import type { GroupByField } from '@queries/soup/grouped/types';
import type { SoupAstBody, SoupAstItemsQueryArgs } from '@queries/soup/items';
import type {
  GraphqlCrmAssociation,
  GraphqlDocumentLiteral,
  GraphqlEntityFilterAst,
  GraphqlFilterPropertiesLiteral,
} from '@service-storage/graphql/generated/graphql';
import { match } from 'ts-pattern';
import {
  isTaskDateSort,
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

type TaskAst = BackendAstNode;

const entityPropertyLiteral = (
  definitionId: string,
  entityId: string
): TaskAst => ({
  l: { pd: definitionId, v: { er: entityId } },
});

const documentScope = (tab: TaskTab, userId: string | undefined): TaskAst => {
  const task = literal('dst', 'task');
  if ((tab === 'my-tasks' || tab === 'created-by-me') && !userId) {
    return literal('id', NIL_UUID);
  }
  if (tab === 'created-by-me') {
    return { '&': [task, literal('o', userId)] };
  }

  return task;
};

const propertyScope = (
  tab: TaskTab,
  userId: string | undefined,
  compiledFacets: TaskAst | undefined,
  reference: TaskReferenceScope | undefined,
  dates: { dueDate?: TaskDatePredicate; startDate?: TaskDatePredicate }
): TaskAst | undefined => {
  const groups: TaskAst[] = [];
  if (compiledFacets) groups.push(compiledFacets);
  const dateScope = (definitionId: string, predicate?: TaskDatePredicate) => {
    if (!predicate) return;
    const value: TaskAst = {
      l: {
        pd: definitionId,
        et: 'TASK',
        v: { dr: 'dateRange' in predicate ? predicate.dateRange : {} },
      },
    };
    groups.push(
      'hasDate' in predicate && !predicate.hasDate ? { '!': value } : value
    );
  };
  dateScope(SYSTEM_PROPERTY_IDS.DUE_DATE, dates.dueDate);
  dateScope(SYSTEM_PROPERTY_IDS.START_DATE, dates.startDate);

  if (tab === 'my-tasks' && userId) {
    groups.push(entityPropertyLiteral(SYSTEM_PROPERTY_IDS.ASSIGNEES, userId));
  }
  if (reference) {
    groups.push(
      entityPropertyLiteral(reference.propertyDefinitionId, reference.entityId)
    );
  }

  return combine('&', groups);
};

const nonTaskTargets = {
  calf: literal('id', NIL_UUID),
  callf: literal('CallId', NIL_UUID),
  ccf: literal('id', NIL_UUID),
  cf: literal('cid', NIL_UUID),
  chanf: literal('ChannelId', NIL_UUID),
  cthf: literal('ThreadId', NIL_UUID),
  ef: literal('ThreadId', NIL_UUID),
  fef: literal('id', NIL_UUID),
  pf: literal('pids', NIL_UUID),
};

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

/** The Soup CRM association naming the record. */
export const taskCrmAssociation = (crm: TaskCrmScope) =>
  match(crm)
    .with({ type: 'activity' }, () => 'activity' as const)
    .with({ type: 'company' }, ({ id }) => ({ company: id }))
    .with({ type: 'contact' }, ({ id }) => ({ contact: id }))
    .exhaustive(() => {
      throw new Error('Unsupported CRM task scope');
    });

/** Builds the concrete Soup AST used only by the production Tasks view. */
export function buildTaskQuery(
  options: BuildTaskQueryOptions
): SoupAstItemsQueryArgs {
  const primarySort = options.sort[0];
  const requestedSort = primarySort?.id ?? 'updated_at';
  const featureSort =
    (options.searching || options.nameContains) && isTaskDateSort(requestedSort)
      ? 'updated_at'
      : requestedSort;
  const propertySort = taskPropertySort(featureSort);
  let sortDirection = taskSortDirection(featureSort);
  if (primarySort?.reversed && !isTaskDateSort(featureSort)) {
    sortDirection = sortDirection === 'asc' ? 'desc' : 'asc';
  }
  const sortMethod = match(featureSort)
    .with('updated_at', 'created_at', 'viewed_at', (sort) => sort)
    .with('title', () => 'name' as const)
    .otherwise(() => 'property' as const);
  const compiledFacets = compileFacets(options.facets, TASK_FACETS, {
    ...(options.facetContext ?? EMPTY_TASK_FACET_CONTEXT),
    viewerId: options.userId,
  });

  const properties = propertyScope(
    options.tab,
    options.userId,
    compiledFacets.propf,
    options.reference,
    { dueDate: options.dueDate, startDate: options.startDate }
  );

  const taskDocuments = documentScope(options.tab, options.userId);

  const documents =
    combine(
      '&',
      [
        taskDocuments,
        compiledFacets.df,
        options.nameContains ? literal('nc', options.nameContains) : undefined,
      ].filter((node): node is TaskAst => node !== undefined)
    ) ?? taskDocuments;

  const body: SoupAstBody = {
    ...nonTaskTargets,
    df: documents,
  };

  if (properties) body.propf = properties;
  if (options.crm) body.crma = taskCrmAssociation(options.crm);

  return {
    params: {
      expand: true,
      limit: 100,
      sort_method: sortMethod,
      sort_property_definition_id: propertySort?.propertyDefinitionId,
      sort_direction: sortDirection,
    },
    body,
    groupBy:
      options.board && options.groupBy === 'project'
        ? {
            type: 'property',
            propertyDefinitionId: SYSTEM_PROPERTY_IDS.PROJECT,
          }
        : taskGroupByField(options.groupBy, options.calendar),
  };
}

type DocumentTree = FacetTree<'df'>;
type PropertyTree = FacetTree<'propf'>;

/** Joins trees left to right, `(a & b) & c`, as `combine` does. */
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

/** `documentScope` as a GraphQL document tree. */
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

/** `propertyScope` as a GraphQL properties tree. */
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

/** `nonTaskTargets` as GraphQL filter trees. */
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

/** `taskCrmAssociation` as the GraphQL CRM association. */
const taskGraphqlCrmAssociation = (
  crm: TaskCrmScope
): GraphqlCrmAssociation => {
  const association = taskCrmAssociation(crm);
  return association === 'activity' ? { activity: true } : association;
};

/**
 * The GraphQL `filters` input of `buildTaskQuery`: the same task, facet,
 * property and CRM predicates, for the flat and the grouped read alike.
 */
export function buildTaskSoupFilters(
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
