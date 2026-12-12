import { analytics } from '@app/lib/analytics';
import { t } from '@app/lib/i18n';
import { TRACE_PARENT_CONTEXT_KEY } from '@app/lib/urql-solid/trace-parent-exchange';
import { useFlow } from '@app/observability/flow';
import { contentReference } from '@components/app/split-layout/content-reference';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { toast } from '@core/component/Toast/Toast';
import { noteAppReviewMoment } from '@core/mobile/appReview';
import { fireAndForget } from '@core/util/fireAndForget';
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { optimisticMutationDispositionOf } from '@graphql-cache/exchange/optimistic';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import { entityPropertyFromApi } from '@property/api/converters';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import type {
  Property,
  PropertyApiValues,
  PropertyDefinitionDomain,
  PropertyOption,
} from '@property/types';
import { isInstantiatedProperty } from '@property/utils';
import {
  needsDefinitionOptions,
  withDefinitionOptions,
} from '@property/utils/select-options';
import { isCompletedStatus } from '@property/utils/task-status';
import { refreshCrmAssociatedSoupQueries } from '@queries/soup/crm-association';
import { notifyEntityPropertyEntityChanged } from '@queries/soup/graphql/entity-property-revalidation';
import { DeleteEntityPropertyDocument } from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlCacheHost,
  getGraphqlSoupClient,
  hasGraphqlCacheHost,
} from '@service-storage/graphql-soup';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import { CombinedError } from '@urql/core';
import { type Accessor, batch, createMemo } from 'solid-js';
import { propertiesServiceClient } from '../../service-clients/service-properties/client';
import type { EntityType } from '../../service-clients/service-properties/generated/schemas/entityType';
import type { PropertyOwner } from '../../service-clients/service-properties/generated/schemas/propertyOwner';
import type { PropertyTargetEntityType } from '../../service-clients/service-properties/generated/schemas/propertyTargetEntityType';
import { queryClient } from '../client';
import { bumpSoupEntityTouchedAt } from '../soup/cache';
import type { SoupTransaction } from '../soup/normalized-cache/types';
import { refreshPropertyQueries } from '../soup/property-queries';
import { type MutationCallbacks, withCallbacks } from '../utils';
import { useListPropertiesQuery } from './definitions';
import {
  type AddEntityPropertyInput,
  type BulkSaveEntityPropertiesInput,
  createGraphqlAddEntityPropertyMutation,
  createGraphqlBulkSaveEntityPropertiesMutation,
  createGraphqlEntityPropertiesQuery,
  type EntityPropertyMutationDisposition,
  refetchGraphqlInitiativeProperties,
} from './graphql/entity';
import { updateGraphqlEntityPropertyOptions } from './graphql/entity-options';
import {
  readFirstOpenBlocker,
  readUneditableDependencyTask,
} from './graphql/task-dependencies';
import {
  type BulkUpdateEntityPropertyOptionsParams,
  bulkEntityPropertyOptionsKey,
} from './in-flight-options';
import { propertiesKeys } from './keys';
import type { EntityPropertyOptionSelection } from './option-deltas';
import { propertySaveRefusal } from './save-refusal';

function toPropertyTargetEntityType(
  entityType: EntityType | PropertyTargetEntityType
): PropertyTargetEntityType {
  if (entityType === 'TASK') return 'DOCUMENT';
  if (entityType === 'CALENDAR_EVENT') {
    // Not a property target yet; surface a real error instead of a bad request.
    throw new Error('calendar events do not support properties');
  }
  return entityType;
}

/**
 * An entity's properties from the properties service, metadata included, so
 * consumers with different `includeMetadata` values share one cache entry and
 * one request.
 */
async function fetchRestEntityProperties(
  entityType: EntityType,
  entityId: string
): Promise<Property[]> {
  const data = await throwOnErr(
    async () =>
      await propertiesServiceClient.getEntityProperties({
        entity_type: toPropertyTargetEntityType(entityType),
        entity_id: entityId,
        query: { include_metadata: true },
      })
  );
  return data.properties.flatMap((property) => {
    try {
      return [entityPropertyFromApi(property)];
    } catch (error) {
      console.warn('Skipping property with unsupported type', error);
      return [];
    }
  });
}

/** Read an entity's current properties through the shared entity query. */
export function fetchEntityProperties(
  entityType: EntityType,
  entityId: string
): Promise<Property[]> {
  return queryClient.fetchQuery({
    queryKey: propertiesKeys.entity({ entityType, entityId }).queryKey,
    queryFn: () => fetchRestEntityProperties(entityType, entityId),
    staleTime: 0,
  });
}

// Cached callbacks outlive the caller; only plain values enter here.
function entityPropertiesQueryOptions(
  entityType: EntityType,
  entityId: string,
  enabled: boolean,
  includeMetadata: boolean
) {
  return queryOptions({
    queryKey: propertiesKeys.entity({ entityType, entityId }).queryKey,
    enabled,
    queryFn: () => fetchRestEntityProperties(entityType, entityId),
    select: (properties: Property[]) =>
      includeMetadata
        ? properties
        : properties.filter((property) => property.isMetadata !== true),
    staleTime: 0,
  });
}

export function useEntityPropertiesQuery(
  entityType: Accessor<EntityType>,
  entityId: Accessor<string>,
  includeMetadata: boolean
) {
  // Metadata properties are computed by the REST properties endpoint and are
  // not part of the GraphQL Soup property edge. USER is not represented in
  // Soup either. The GraphQL adapter owns those eligibility details.
  const graphqlQuery = createGraphqlEntityPropertiesQuery({
    entityType,
    entityId,
    enabled: () => entityType() === 'INITIATIVE' || !includeMetadata,
  });

  const usesGraphql = graphqlQuery.isEnabled;

  const restQuery = useQuery(
    () => {
      const id = entityId();
      return entityPropertiesQueryOptions(
        entityType(),
        id,
        !usesGraphql() && id.length > 0,
        includeMetadata
      );
    },
    () => queryClient
  );

  // GraphQL properties carry a select's option IDs without its options or
  // definition owner, whereas REST carries both. Take options and owners from
  // every definition the viewer can see (the list item actions keep loaded),
  // held back until its first answer so neither option IDs nor wrong ownership
  // show meanwhile. If the catalog read fails with nothing cached, non-system
  // properties keep GraphQL's placeholder `{ scope: 'system' }` owner so
  // ownership stays unresolved (and company Deal Stage stays read-only) until
  // the catalog confirms team or user ownership.
  const needsOptions = createMemo(() =>
    (graphqlQuery.result.data ?? []).some(needsDefinitionOptions)
  );
  const definitionsQuery = useListPropertiesQuery(
    () => ({ scope: 'all', includeOptions: true }),
    () => usesGraphql() && needsOptions()
  );
  const definitionsById = createMemo(() => {
    const options = new Map<string, PropertyOption[]>();
    const owners = new Map<string, PropertyOwner>();
    if (definitionsQuery.isPending) return { options, owners };
    for (const item of definitionsQuery.data ?? []) {
      if ('definition' in item) {
        options.set(item.definition.id, item.property_options);
        if (item.definition.owner) {
          owners.set(item.definition.id, item.definition.owner);
        }
      }
    }
    return { options, owners };
  });
  const graphqlProperties = createMemo(() => {
    const properties = graphqlQuery.result.data;
    const { options, owners } = definitionsById();
    return properties && withDefinitionOptions(properties, options, owners);
  });
  const awaitsOptions = () => needsOptions() && definitionsQuery.isLoading;

  return {
    get data() {
      if (
        entityType() === 'INITIATIVE' &&
        graphqlQuery.result.error?.graphQLErrors.some((error) =>
          ['UNAUTHORIZED', 'FORBIDDEN', 'NOT_FOUND'].includes(
            String(error.extensions.code)
          )
        )
      )
        return [];
      if (!usesGraphql()) return restQuery.data;
      return awaitsOptions() ? undefined : graphqlProperties();
    },
    get error() {
      return usesGraphql() ? graphqlQuery.result.error : restQuery.error;
    },
    get isLoading() {
      return usesGraphql()
        ? graphqlQuery.result.isLoading || awaitsOptions()
        : restQuery.isLoading;
    },
    get isFetching() {
      return usesGraphql()
        ? graphqlQuery.result.isFetching
        : restQuery.isFetching;
    },
    refetch() {
      if (entityId().length === 0) return Promise.resolve(undefined);
      return usesGraphql() ? graphqlQuery.refetch() : restQuery.refetch();
    },
    /** Whether a saved value reaches this query through the cache's own write. */
    get isCacheMaintained() {
      return usesGraphql() && hasGraphqlCacheHost();
    },
  };
}

async function invalidatePropertiesForEntity(
  entityType: EntityType | PropertyTargetEntityType,
  entityId: string
) {
  notifyEntityPropertyEntityChanged(entityType, entityId);
  const invalidate = queryClient.invalidateQueries({
    queryKey: propertiesKeys.entity({ entityType, entityId }).queryKey,
  });
  if (entityType !== 'INITIATIVE') {
    await invalidate;
    return;
  }
  // Attaching/removing a property changes the initiative's property link list,
  // which cannot be inferred from the returned property record alone.
  await Promise.all([invalidate, refetchGraphqlInitiativeProperties(entityId)]);
}

function getPropertyDefinitionId(
  property: Property | PropertyDefinitionDomain
): string {
  return isInstantiatedProperty(property)
    ? property.propertyDefinitionId
    : property.id;
}

type DeleteEntityPropertyParams = {
  entityPropertyId: string;
  entityType: EntityType;
  entityId: string;
};

export function useDeleteEntityPropertyMutation(
  callbacks?: MutationCallbacks<void, Error, DeleteEntityPropertyParams>
) {
  return useMutation(() => ({
    mutationFn: async (vars: DeleteEntityPropertyParams) => {
      if (vars.entityType !== 'USER' && vars.entityType !== 'CALENDAR_EVENT') {
        const result = await getGraphqlSoupClient()
          .mutation(DeleteEntityPropertyDocument, {
            entityType: toPropertyTargetEntityType(vars.entityType),
            entityId: vars.entityId,
            entityPropertyId: vars.entityPropertyId,
          })
          .toPromise();
        const disposition = optimisticMutationDispositionOf(result);
        if (disposition?.kind === 'queued') return;
        if (disposition?.kind === 'permanently-failed') throw disposition.error;
        if (result.error) throw result.error;
        if (!result.data) throw new Error('Property removal returned no data');
        return;
      }
      await throwOnErr(
        async () =>
          await propertiesServiceClient.deleteEntityProperty({
            entity_property_id: vars.entityPropertyId,
          })
      );
    },
    ...withCallbacks<void, Error, DeleteEntityPropertyParams>(
      {
        onSuccess: (_data, variables) => {
          // The removed row may have been a Companies or Contacts value.
          fireAndForget(refreshCrmAssociatedSoupQueries(), 'entity-properties');
          // Deletion carries an assignment ID, not its definition; refresh property-dependent lists.
          fireAndForget(refreshPropertyQueries(), 'entity-properties');
          return invalidatePropertiesForEntity(
            variables.entityType,
            variables.entityId
          );
        },
        onError(error, variables) {
          console.error('Failed to delete property', error);
          toast.failure('Failed to delete property');
          return invalidatePropertiesForEntity(
            variables.entityType,
            variables.entityId
          );
        },
      },
      callbacks
    ),
  }));
}

type AddEntityPropertyParams = AddEntityPropertyInput;

/** Transport-neutral mutation interface for property attachments. */
export type AddEntityPropertyMutation = {
  readonly isPending: boolean;
  readonly error: Error | null;
  mutate(variables: AddEntityPropertyParams): void;
  mutateAsync(variables: AddEntityPropertyParams): Promise<void>;
};

/** Adds a property through GraphQL. */
export function useAddEntityPropertyMutation(
  callbacks?: MutationCallbacks<void, Error, AddEntityPropertyParams>
): AddEntityPropertyMutation {
  const graphqlMutation = createGraphqlAddEntityPropertyMutation<unknown>({
    onMutate: (variables) =>
      callbacks?.onMutate?.(variables, undefined as never),
    onSuccess: async (variables, context) => {
      await invalidatePropertiesForEntity(
        variables.entityType,
        variables.entityId
      );
      await callbacks?.onSuccess?.(
        undefined,
        variables,
        context,
        undefined as never
      );
    },
    onError: async (error, variables, context) => {
      console.error('Failed to add property', error);
      toast.failure('Failed to add property');
      await invalidatePropertiesForEntity(
        variables.entityType,
        variables.entityId
      );
      await callbacks?.onError?.(error, variables, context, undefined as never);
    },
    onSettled: async (error, variables, context) => {
      await callbacks?.onSettled?.(
        undefined,
        error,
        variables,
        context,
        undefined as never
      );
    },
  });

  return {
    get isPending() {
      return graphqlMutation.isPending;
    },
    get error() {
      return graphqlMutation.error ?? null;
    },
    mutate(variables) {
      graphqlMutation.mutate(variables);
    },
    async mutateAsync(variables) {
      const result = await graphqlMutation.mutateAsync(variables);
      if (result.error) throw result.error;
    },
  };
}

type BulkUpdateEntityPropertyOptionsContext = unknown;

type BulkUpdateEntityPropertyOptionsResult = {
  selections: EntityPropertyOptionSelection[];
};

/**
 * Persists a complete multi-select selection across one or more properties in a
 * single transactional request, then refreshes the property lists that the
 * final option ids the server returns affect. Commits for the same entity are
 * serialized via a mutation scope, so concurrent edits can't interleave.
 */
export function useBulkUpdateEntityPropertyOptionsMutation(
  entityId: string,
  callbacks?: MutationCallbacks<
    BulkUpdateEntityPropertyOptionsResult,
    Error,
    BulkUpdateEntityPropertyOptionsParams,
    BulkUpdateEntityPropertyOptionsContext
  >
) {
  return useMutation(() => ({
    mutationKey: bulkEntityPropertyOptionsKey(entityId),
    scope: { id: `entity-property-options:${entityId}` },
    mutationFn: async (
      variables: BulkUpdateEntityPropertyOptionsParams
    ): Promise<BulkUpdateEntityPropertyOptionsResult> => {
      // The per-entity scope that serializes commits and the in-flight overlay
      // both read this mutation's state.
      return {
        selections: await updateGraphqlEntityPropertyOptions(variables),
      };
    },
    ...withCallbacks<
      BulkUpdateEntityPropertyOptionsResult,
      Error,
      BulkUpdateEntityPropertyOptionsParams,
      BulkUpdateEntityPropertyOptionsContext
    >(
      {
        onSuccess: ({ selections }, variables) => {
          for (const selection of selections) {
            fireAndForget(
              refreshPropertyQueries(selection.propertyDefinitionId, {
                includeOptionFilters: true,
                unmaintainedOnly: true,
              }),
              'entity-properties'
            );
          }
          return invalidatePropertiesForEntity(
            variables.entityType,
            variables.entityId
          );
        },
        onError: (error, variables) => {
          console.error('Failed to update tags', error);
          toast.failure(
            thrownResultErrorHasCode(error, 'FORBIDDEN')
              ? 'Edit permissions are required to update tags'
              : 'Failed to update tags'
          );
          return invalidatePropertiesForEntity(
            variables.entityType,
            variables.entityId
          );
        },
      },
      callbacks
    ),
  }));
}

/**
 * Task system property ids → the `property` name reported on `update_entity`.
 * Non-task properties (custom properties, tags, ...) are not tracked here.
 */
const TRACKED_TASK_PROPERTIES: Record<string, string> = {
  [SYSTEM_PROPERTY_IDS.STATUS]: 'status',
  [SYSTEM_PROPERTY_IDS.PRIORITY]: 'priority',
  [SYSTEM_PROPERTY_IDS.ASSIGNEES]: 'assignees',
  [SYSTEM_PROPERTY_IDS.DUE_DATE]: 'due_date',
};

/**
 * Emits a generic `update_entity` event for a saved task system property.
 * Gated on the property being one of the task system properties, so saves on
 * other entities/properties never fire. Call only on save success.
 */
function trackTaskPropertySave(
  entityId: string,
  propertyId: string,
  apiValues: PropertyApiValues
) {
  const property = TRACKED_TASK_PROPERTIES[propertyId];
  if (!property) return;

  const detail: Record<string, unknown> = {};
  if (property === 'status') {
    const newStatus =
      apiValues.valueType === 'SELECT_STRING'
        ? (apiValues.values?.[0] ?? undefined)
        : undefined;
    if (!newStatus) return;
    detail.newStatus = newStatus;
    detail.completed = isCompletedStatus(newStatus);
  } else if (property === 'priority') {
    detail.newPriority =
      apiValues.valueType === 'SELECT_STRING'
        ? (apiValues.values?.[0] ?? undefined)
        : undefined;
  } else if (property === 'assignees') {
    detail.assigneeCount =
      apiValues.valueType === 'ENTITY' ? (apiValues.refs?.length ?? 0) : 0;
  } else if (property === 'due_date') {
    detail.hasDueDate =
      apiValues.valueType === 'DATE' && apiValues.value != null;
  }

  analytics.track('update_entity', {
    entityType: 'task',
    entityId,
    property,
    source: 'property_editor',
    ...detail,
  });
  if (detail.completed === true) noteAppReviewMoment('task_completed');
}

type BulkSaveEntityPropertiesParams = BulkSaveEntityPropertiesInput;

type BulkSaveEntityPropertiesContext = {
  /** Index-aligned with `variables.properties`. */
  soupTxns: Array<SoupTransaction | undefined>;
  dependencyAccess?: { taskIds: string[]; generation: string };
};

/** Properties whose values decide which items a CRM record lists. */
const CRM_ASSOCIATION_PROPERTY_IDS: readonly string[] = [
  SYSTEM_PROPERTY_IDS.COMPANIES,
  SYSTEM_PROPERTY_IDS.CONTACTS,
];

/**
 * Whether a property's values decide which items a CRM record lists: the
 * built-in Companies and Contacts properties, and a custom entity property,
 * which lists a task on the records it references.
 */
function decidesCrmAssociation(
  property: Property | PropertyDefinitionDomain
): boolean {
  if (
    CRM_ASSOCIATION_PROPERTY_IDS.includes(getPropertyDefinitionId(property))
  ) {
    return true;
  }
  if (property.valueType !== 'ENTITY') return false;

  // Properties read over GraphQL carry no owner, so the built-in flag decides.
  const builtIn = isInstantiatedProperty(property)
    ? (property.isSystemProperty ?? false)
    : property.isSystem;
  return !builtIn && property.owner.scope !== 'database';
}

function invalidatePropertySaveCaches(
  item: BulkSaveEntityPropertiesParams['properties'][number]
): void {
  fireAndForget(
    invalidatePropertiesForEntity(item.entityType, item.entityId),
    'entity-properties'
  );
  fireAndForget(
    refreshPropertyQueries(getPropertyDefinitionId(item.property)),
    'entity-properties'
  );
  // CRM record lists resolve membership on the server, not from these rows.
  if (decidesCrmAssociation(item.property)) {
    fireAndForget(refreshCrmAssociatedSoupQueries(), 'entity-properties');
  }
}

function handleCommittedPropertySave(
  item: BulkSaveEntityPropertiesParams['properties'][number],
  disposition: EntityPropertyMutationDisposition
): void {
  if (disposition.kind !== 'committed') return;

  // A saved property is the viewer's own touch (a PropertyChanged activity),
  // so Recent moves the item now rather than after a later refetch.
  bumpSoupEntityTouchedAt(item.entityId);
  trackTaskPropertySave(
    item.entityId,
    getPropertyDefinitionId(item.property),
    item.apiValues
  );
}

/** Capture changed endpoints before normalized optimistic writes can replace their values. */
function dependencyAccessCheck(variables: BulkSaveEntityPropertiesParams) {
  const taskIds = new Set<string>();
  for (const item of variables.properties) {
    const id = getPropertyDefinitionId(item.property);
    if (
      id !== SYSTEM_PROPERTY_IDS.DEPENDS_ON &&
      id !== SYSTEM_PROPERTY_IDS.BLOCKING
    )
      continue;
    if (item.apiValues.valueType !== 'ENTITY') continue;
    if (id === SYSTEM_PROPERTY_IDS.DEPENDS_ON) taskIds.add(item.entityId);
    const before = new Set(
      isInstantiatedProperty(item.property) &&
        item.property.valueType === 'ENTITY'
        ? (item.property.value?.map((reference) => reference.entity_id) ?? [])
        : []
    );
    const after = new Set(
      item.apiValues.refs?.map((reference) => reference.entity_id) ?? []
    );
    if (id === SYSTEM_PROPERTY_IDS.BLOCKING) {
      for (const taskId of before) if (!after.has(taskId)) taskIds.add(taskId);
      for (const taskId of after) if (!before.has(taskId)) taskIds.add(taskId);
    }
  }
  return taskIds.size
    ? { taskIds: [...taskIds], generation: cacheSessionGeneration.capture() }
    : undefined;
}

async function reportDependencyAccessFailure(
  access: BulkSaveEntityPropertiesContext['dependencyAccess']
) {
  if (!access || !cacheSessionGeneration.isCurrent(access.generation)) return;
  let name: string | undefined;
  try {
    name = await readUneditableDependencyTask(
      access.taskIds,
      access.generation
    );
  } catch {
    // Optional diagnosis never delays or replaces rollback of the rejected save.
  }
  if (!cacheSessionGeneration.isCurrent(access.generation)) return;
  toast.failure(
    name
      ? t('entityActions.taskDependencyEditDeniedError', { name })
      : t('entityActions.taskDependencyAccessDeniedError')
  );
}

async function reportBulkPropertySaveFailure(
  error: Error,
  variables: BulkSaveEntityPropertiesParams,
  openTask: (taskId: string) => void,
  flow: ReturnType<typeof useFlow>,
  context?: BulkSaveEntityPropertiesContext
): Promise<void> {
  const dependency = variables.properties.some((item) => {
    const id = getPropertyDefinitionId(item.property);
    return (
      id === SYSTEM_PROPERTY_IDS.DEPENDS_ON ||
      id === SYSTEM_PROPERTY_IDS.BLOCKING
    );
  });
  if (dependency && error instanceof CombinedError) {
    const codes = new Set(
      error.graphQLErrors.map((error) => error.extensions.code)
    );
    if (codes.has('DEPENDENCY_SELF_REFERENCE')) {
      toast.failure(t('entityActions.taskDependencySelfError'));
      return;
    }
    if (codes.has('DEPENDENCY_CYCLE')) {
      toast.failure(t('entityActions.taskDependencyCycleError'));
      return;
    }
    if (codes.has('DEPENDENCY_FORBIDDEN')) {
      // Release the failed pick now; permission/name enrichment must not hold rollback open.
      fireAndForget(
        flow.task('tasks.dependencies.denial', async (span) => {
          const taskId = context?.dependencyAccess?.taskIds[0];
          if (taskId) span.setAttr('task.id', taskId);
          await reportDependencyAccessFailure(context?.dependencyAccess);
        }),
        'task-dependency-access-feedback'
      );
      return;
    }
  }
  const blockedError =
    error instanceof CombinedError
      ? error.graphQLErrors.find(
          (error) => error.extensions.code === 'TASK_BLOCKED'
        )
      : undefined;
  if (!blockedError) {
    Telemetry.error(error, { surface: 'task-properties' });
    toast.failure(
      propertySaveRefusal(error) ??
        variables.failureMessage ??
        'Failed to save properties'
    );
    return;
  }
  const item = variables.properties.find(
    (item) =>
      getPropertyDefinitionId(item.property) === SYSTEM_PROPERTY_IDS.STATUS
  );
  const rejectedId = blockedError.extensions.taskId;
  const taskId = typeof rejectedId === 'string' ? rejectedId : item?.entityId;
  const blockerId = taskId
    ? await readFirstOpenBlocker(getGraphqlCacheHost(), taskId)
    : undefined;
  const destination = blockerId ?? taskId;
  toast.failure(t('entityActions.taskBlockedCompletion'), {
    actions: destination
      ? [
          {
            label: blockerId
              ? t('entityActions.taskOpenBlocker')
              : t('entityActions.taskViewBlockers'),
            onClick: () => openTask(destination),
          },
        ]
      : undefined,
  });
}

/** Transport-neutral mutation interface exposed to property consumers. */
type PropertySaveOptions = { trace?: TraceContext };

export type BulkSaveEntityPropertiesMutation = {
  readonly isPending: boolean;
  readonly error: Error | null;
  mutate(
    variables: BulkSaveEntityPropertiesParams,
    options?: PropertySaveOptions
  ): void;
  mutateAsync(
    variables: BulkSaveEntityPropertiesParams,
    options?: PropertySaveOptions
  ): Promise<void>;
};

/** Saves entity properties through GraphQL. */
export function useBulkSaveEntityPropertiesMutation(
  callbacks?: MutationCallbacks<
    void,
    Error,
    BulkSaveEntityPropertiesParams,
    BulkSaveEntityPropertiesContext
  >
): BulkSaveEntityPropertiesMutation {
  const { openWithSplit } = useSplitLayout();
  const flow = useFlow();
  const openTask = (taskId: string) => {
    openWithSplit(contentReference('md', taskId), { activate: true });
  };
  const graphqlMutation =
    createGraphqlBulkSaveEntityPropertiesMutation<BulkSaveEntityPropertiesContext>(
      {
        onMutate: async (variables) => {
          const dependencyAccess = dependencyAccessCheck(variables);
          const context = (await callbacks?.onMutate?.(
            variables,
            undefined as never
          )) ?? { soupTxns: [] };
          return { ...context, dependencyAccess };
        },
        onCommitted: handleCommittedPropertySave,
        onSuccess: async (variables, context) => {
          await callbacks?.onSuccess?.(
            undefined,
            variables,
            context ?? { soupTxns: [] },
            undefined as never
          );
        },
        onError: async (error, variables, context) => {
          await reportBulkPropertySaveFailure(
            error,
            variables,
            openTask,
            flow,
            context
          );
          await callbacks?.onError?.(
            error,
            variables,
            context ?? { soupTxns: [] },
            undefined as never
          );
        },
        onSettled: async (error, variables, context) => {
          batch(() => {
            for (const item of variables.properties) {
              invalidatePropertySaveCaches(item);
            }
          });
          await callbacks?.onSettled?.(
            undefined,
            error,
            variables,
            context ?? { soupTxns: [] },
            undefined as never
          );
        },
      }
    );

  return {
    get isPending() {
      return graphqlMutation.isPending;
    },
    get error() {
      return graphqlMutation.error ?? null;
    },
    mutate(variables, options) {
      graphqlMutation.mutate(variables, {
        context: options?.trace
          ? { [TRACE_PARENT_CONTEXT_KEY]: options.trace }
          : undefined,
      });
    },
    async mutateAsync(variables, options) {
      const result = await graphqlMutation.mutateAsync(variables, {
        context: options?.trace
          ? { [TRACE_PARENT_CONTEXT_KEY]: options.trace }
          : undefined,
      });
      if (result.error) throw result.error;
    },
  };
}
