import { usePendingEntityAppearance } from '@app/features/entity-appearance/queries/pending-appearance';
import { createUrqlInfiniteQuery } from '@app/lib/urql-solid';
import { createPagedNetworkRevalidation } from '@app/lib/urql-solid/paged-network-revalidation';
import { isResponseFreeNetworkError } from '@core/util/request-error';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { registerActivityRevalidator } from '@queries/activity/push-registry';
import {
  registerActiveGraphqlSoupQuery,
  registerGraphqlSoupRevalidations,
} from '@queries/soup/graphql/active-queries';
import {
  balancedOr,
  buildGraphqlEntitySoupInput,
} from '@queries/soup/graphql/entity-input';
import { registerInitiativeListReader } from '@queries/soup/graphql/initiative-list-revalidation';
import { mapGraphqlProperties } from '@queries/soup/graphql/record-fields';
import { createTrailingRefetch } from '@queries/trailing-refetch';
import {
  type GraphqlCrmAssociation,
  type GraphqlFilterPropertiesExpr,
  type GraphqlInitiativeExpr,
  ProjectSoupDocument,
  type ProjectSoupQuery,
  type ProjectSoupQueryVariables,
  type SoupInput,
} from '@service-storage/graphql/generated/graphql';
import type { Client } from '@urql/core';
import { type Accessor, createMemo, onCleanup, untrack } from 'solid-js';
import { match } from 'ts-pattern';
import { readEntityAppearance } from '../../entity-appearance/core/appearance';
import type { ProjectRow, ProjectsSource } from '../context/projects-context';
import type { ProjectFilters } from '../core/project';
import { projectProperties } from './project-properties';
import { namesAnyProject, withoutLiveCache } from './project-revalidation';

// An unknown record type names no record, so the query matches nothing.
const NIL_RECORD_ID = '00000000-0000-0000-0000-000000000000';

/**
 * The server resolves the record's projects: those whose Companies or Contacts
 * property names it or whose Discussion mentions it (for a company, also any
 * of its contacts).
 */
function crmAssociation(
  record: NonNullable<ProjectFilters['crmRecord']>
): GraphqlCrmAssociation {
  return match(record)
    .with({ type: 'company' }, ({ id }) => ({ company: id }))
    .with({ type: 'contact' }, ({ id }) => ({ contact: id }))
    .exhaustive(() => ({ company: NIL_RECORD_ID }));
}

/** Use the same bounded, authorized Soup cursor as tasks, scoped to initiatives. */
export function projectSoupInput(
  filters: ProjectFilters,
  timeZone?: string
): SoupInput {
  const input = buildGraphqlEntitySoupInput(
    'INITIATIVE',
    '00000000-0000-0000-0000-000000000000'
  );
  if (!input?.initial) throw new Error('Initiative Soup input is unavailable');
  const predicates: GraphqlInitiativeExpr[] = [{ literal: { include: true } }];
  if (filters.owner) predicates.push({ literal: { owner: filters.owner } });
  if (filters.query)
    predicates.push({ literal: { nameContains: filters.query } });
  if (filters.dueBefore)
    predicates.push({ literal: { dueBefore: filters.dueBefore } });
  if (filters.dueAfter)
    predicates.push({ literal: { dueAfter: filters.dueAfter } });
  const properties: GraphqlFilterPropertiesExpr[] = [];
  for (const [propertyDefinitionId, option] of [
    [SYSTEM_PROPERTY_IDS.STATUS, filters.status],
    [SYSTEM_PROPERTY_IDS.PRIORITY, filters.priority],
  ] as const) {
    if (option)
      properties.push({
        literal: {
          entityType: 'INITIATIVE',
          propertyDefinitionId,
          value: { selectOption: option },
        },
      });
  }
  // A project with any selected tag matches; tags AND with the other facets.
  const tagClauses = (filters.tags ?? []).map(
    ({ propertyDefinitionId, optionId }): GraphqlFilterPropertiesExpr => ({
      literal: {
        entityType: 'INITIATIVE',
        propertyDefinitionId,
        value: { selectOption: optionId },
      },
    })
  );
  // Balanced, since the server caps filter nesting and a left-leaning chain
  // of a few dozen tags would exceed it.
  const anyTag = balancedOr(tagClauses);
  if (anyTag) properties.push(anyTag);
  if (filters.assignee)
    properties.push({
      literal: {
        entityType: 'INITIATIVE',
        propertyDefinitionId: SYSTEM_PROPERTY_IDS.ASSIGNEES,
        value: { entityRef: filters.assignee },
      },
    });
  return {
    initial: {
      ...input.initial,
      limit: 50,
      sortMethod: filters.sort === 'created' ? 'CREATED_AT' : 'UPDATED_AT',
      sortDirection: 'DESC',
      ...(timeZone && { timeZone }),
      filters: {
        ...input.initial.filters,
        ...(filters.crmRecord
          ? { crmAssociation: crmAssociation(filters.crmRecord) }
          : {}),
        initiativeFilter: predicates.reduce((left, right) => ({
          and: { left, right },
        })),
        ...(properties.length
          ? {
              propertiesFilter: properties.reduce((left, right) => ({
                and: { left, right },
              })),
            }
          : {}),
      },
    },
  };
}

const accessLevels = {
  VIEW: 'view',
  COMMENT: 'comment',
  EDIT: 'edit',
  OWNER: 'owner',
} as const;

/** Project presentation over the shared Soup entity contract; folders stay distinct. */
export function projectSoupRows(
  items: ProjectSoupQuery['user']['soup']['items']
): ProjectRow[] {
  return items.flatMap((item) => {
    if (item.__typename !== 'GraphqlSoupInitiative') return [];
    const permission = item.viewerPermission;
    const soup = mapGraphqlProperties(item.properties);
    return [
      {
        project: {
          id: item.id,
          name: item.displayName ?? 'Untitled project',
          appearance: readEntityAppearance(item.appearance),
          ...(item.folderId !== undefined ? { folderId: item.folderId } : {}),
          ...(item.parentFolderId !== undefined
            ? { parentFolderId: item.parentFolderId }
            : {}),
          updatedAt: item.metadata.updatedAt ?? '',
          createdAt: item.metadata.createdAt ?? undefined,
          taskCount: item.taskCount,
          completedTaskCount: item.completedTaskCount,
          access:
            permission?.__typename === 'GraphqlAccessLevelPermission'
              ? accessLevels[permission.accessLevel]
              : undefined,
        },
        properties: projectProperties(soup),
        tagProperties: soup.filter(
          (property) => property.definition.data_type === 'TAG'
        ),
      },
    ];
  });
}

export function createProjectSoupSource(
  soupClient: () => Client,
  filters: Accessor<ProjectFilters>,
  enabled: Accessor<boolean>,
  wholeDayZone: Accessor<string | undefined> = () => undefined
): ProjectsSource {
  const pendingAppearance = usePendingEntityAppearance();
  const input = createMemo(() => projectSoupInput(filters(), wholeDayZone()));
  const client = createMemo(soupClient);
  // Without the cache, a committed write reads the list again in cursor order.
  const networkRevalidation = createPagedNetworkRevalidation(() => query, {
    client,
    chain: () => JSON.stringify(input()),
    reads: enabled,
  });
  const query = createUrqlInfiniteQuery<
    ProjectSoupQuery,
    ProjectSoupQueryVariables,
    string | null
  >(() => {
    const initial = input();
    return {
      query: ProjectSoupDocument,
      client: client(),
      context: { networkRevalidation: networkRevalidation() },
      enabled: enabled(),
      initialPageParam: null,
      requestPolicy: 'cache-and-network',
      keepPreviousData: false,
      variables: (cursor) => ({
        input: cursor
          ? {
              continuation: {
                cursor,
                expand: true,
                sortDirection: initial.initial?.sortDirection,
                ...(initial.initial?.timeZone && {
                  timeZone: initial.initial.timeZone,
                }),
              },
            }
          : initial,
      }),
      // A failed read omits `soup` (see `rows`); keep its GraphQL error.
      getNextPageParam: (page) => page.user.soup?.nextCursor,
    };
  });
  const refresh = async () => {
    if (!enabled()) return;
    const result = await query.refetch({ requestPolicy: 'network-only' });
    if (result.error) throw result.error;
  };
  // Every page reads again in one request chain, however many signals arrive.
  const coalesced = createTrailingRefetch(enabled, refresh);
  const loadedProjectIds = () =>
    (query.data?.pages ?? []).flatMap((page) =>
      (page.user.soup?.items ?? []).flatMap((item) =>
        item.__typename === 'GraphqlSoupInitiative' ? [item.id] : []
      )
    );
  // Counts and membership reach no Soup patch, so activity about a loaded
  // project reads the list again; activity about anything else reads nothing.
  // Without a live cache no Soup patch arrives either, and any activity can
  // be a project created or shared elsewhere, so every push reads again.
  onCleanup(
    registerActivityRevalidator({
      client,
      refresh: (entities) =>
        withoutLiveCache() ||
        namesAnyProject(entities, untrack(loadedProjectIds))
          ? coalesced()
          : undefined,
    })
  );
  // A project created, shared, changed or deleted arrives as a Soup patch, and
  // so does a task's status, which moves its project's progress.
  onCleanup(
    registerInitiativeListReader((patches) =>
      patches.updated.size > 0 ||
      patches.deleted ||
      namesAnyProject(patches.taskProjects, untrack(loadedProjectIds))
        ? coalesced()
        : undefined
    )
  );
  onCleanup(registerActiveGraphqlSoupQuery({ isEnabled: enabled, refresh }));
  onCleanup(
    registerGraphqlSoupRevalidations(() => {
      if (!enabled() || !query.isSuccess) return [];
      return (query.data?.pageParams ?? [null]).map((cursor) => ({
        document: ProjectSoupDocument,
        variables: {
          input: cursor
            ? {
                continuation: {
                  cursor,
                  expand: true,
                  sortDirection: input().initial?.sortDirection,
                  ...(input().initial?.timeZone && {
                    timeZone: input().initial?.timeZone,
                  }),
                },
              }
            : input(),
        },
      }));
    })
  );
  const accessLost = () =>
    query.error?.graphQLErrors.some((error) =>
      ['UNAUTHORIZED', 'FORBIDDEN', 'NOT_FOUND'].includes(
        String(error.extensions.code)
      )
    );
  return {
    rows: () => {
      if (!enabled() || query.isPending || accessLost()) return undefined;
      // urql exposes a plain store, so failed background reads may retain the
      // last authorized pages without triggering a Solid resource suspension.
      // An errored field is omitted rather than nulled, so a page from a
      // failed read can lack `soup` despite its generated type. A failed
      // first page leaves the list unloaded; a failed later page keeps the
      // rows before it, with the error shown beside them.
      const pages = query.data?.pages;
      if (!pages) return undefined;
      const failed = pages.findIndex((page) => !page.user.soup);
      if (failed === 0) return undefined;
      const loaded = failed === -1 ? pages : pages.slice(0, failed);
      return projectSoupRows(
        loaded.flatMap((page) => page.user.soup.items)
      ).map((row) => {
        const appearance = pendingAppearance(
          'initiative',
          row.project.id,
          Boolean(query.error)
        );
        return appearance
          ? { ...row, project: { ...row.project, appearance } }
          : row;
      });
    },
    loading: () => enabled() && query.isPending,
    error: () => {
      if (!enabled()) return undefined;
      // keepPreviousData=false fences filter changes. A complete cached page,
      // including an empty one, remains usable when only its refresh failed.
      if (
        isResponseFreeNetworkError(query.error) &&
        query.data !== undefined &&
        !query.isFetchNextPageError
      ) {
        return undefined;
      }
      return query.error ?? undefined;
    },
    hasMore: () => enabled() && query.hasNextPage,
    loadingMore: () => enabled() && query.isFetchingNextPage,
    loadMore: async () => {
      if (enabled()) await query.fetchNextPage();
    },
    refresh,
  };
}
