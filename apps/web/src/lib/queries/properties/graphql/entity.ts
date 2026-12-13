import { createUrqlMutation } from '@app/lib/urql-solid/create-urql-mutation';
import { createUrqlQuery } from '@app/lib/urql-solid/create-urql-query';
import type { UrqlMutationExecutor } from '@app/lib/urql-solid/types';
import { fireAndForget } from '@core/util/fireAndForget';
import { soupPropertyToProperty } from '@entity/extractors-property/property-helpers';
import {
  optimisticMutationContext,
  optimisticMutationDispositionOf,
} from '@graphql-cache/exchange/optimistic';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { propertyValueToApi } from '@property/api/converters';
import type {
  Property,
  PropertyApiValues,
  PropertyDefinitionDomain,
} from '@property/types';
import { withProjectStatusOptions } from '@property/utils/select-options';
import { isInstantiatedProperty } from '@property/utils/typeGuards';
import { wholeDayDates, wholeDayZone } from '@property/utils/whole-day';
import { mapGraphqlProperties } from '@queries/soup/graphql/record-fields';
import type { EntityReference } from '@service-properties/generated/schemas/entityReference';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import type { PropertyTargetEntityType } from '@service-properties/generated/schemas/propertyTargetEntityType';
import type { SetPropertyValue } from '@service-properties/generated/schemas/setPropertyValue';
import type { SoupProperty } from '@service-storage/generated/schemas/soupProperty';
import {
  EntityPropertiesDocument,
  type EntityPropertiesQuery,
  type EntityPropertiesQueryVariables,
  type GraphqlEntityReferenceInput,
  type GraphqlPropertyTargetEntityType,
  type GraphqlSetPropertyValue,
  SetEntityPropertyDocument,
  type SetEntityPropertyMutation,
  type SetEntityPropertyMutationVariables,
  SetTaskPropertyDocument,
  type SoupEntityInput,
} from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import { CombinedError, type OperationResult } from '@urql/core';
import { type Accessor, createMemo } from 'solid-js';
import { match } from 'ts-pattern';
import { v5 as uuidv5 } from 'uuid';
import {
  type buildOptimisticGroupedPropertyUpdates,
  createGroupedPropertyPreparation,
  groupedPropertyKeys,
  type PrepareGroupedPropertyUpdates,
} from '../../soup/grouped/graphql-optimistic';
import { buildOptimisticSetEntityProperty } from '../graphql-optimistic';
import { buildPropertyAssignmentLinks } from './assignment-links';
import { observePropertyMutationSettlements } from './mutation-settlements';
import {
  isTaskDependencyProperty,
  repairTaskDependencies,
  taskDependencyDelta,
  taskDependencyRecipe,
} from './task-dependencies';

/** Builds the input used to load one entity's properties. */
export function buildEntityPropertiesInput(
  entityType: EntityType,
  entityId: string
): SoupEntityInput | undefined {
  const soupEntityType = match(entityType)
    .returnType<SoupEntityInput['entityType'] | undefined>()
    .with('DOCUMENT', 'TASK', () => 'DOCUMENT')
    .with('PROJECT', () => 'PROJECT')
    .with('CHAT', () => 'CHAT')
    .with('THREAD', () => 'EMAIL_THREAD')
    .with('CHANNEL', () => 'CHANNEL')
    .with('CALL_RECORD', () => 'CALL')
    .with('COMPANY', () => 'CRM_COMPANY')
    .with('CONTACT', () => 'CRM_CONTACT')
    .with('CALENDAR_EVENT', () => 'CALENDAR_EVENT')
    .with('INITIATIVE', () => 'INITIATIVE')
    .with('DATABASE_ROW', () => 'DATABASE_ROW')
    // Users carry no Soup properties.
    .with('USER', () => undefined)
    .exhaustive(() => undefined);
  return soupEntityType && { entityType: soupEntityType, entityId };
}

type GraphqlEntityPropertiesQueryOptions = {
  entityType: Accessor<EntityType>;
  entityId: Accessor<string>;
  enabled: Accessor<boolean>;
};

/** Creates the live urql query for one Soup-backed entity's properties. */
export function createGraphqlEntityPropertiesQuery(
  options: GraphqlEntityPropertiesQueryOptions
) {
  const input = createMemo(() => {
    const entityId = options.entityId();
    if (!options.enabled() || entityId.length === 0) return undefined;
    return buildEntityPropertiesInput(options.entityType(), entityId);
  });

  const result = createUrqlQuery<
    EntityPropertiesQuery,
    EntityPropertiesQueryVariables,
    Property[]
  >(() => {
    const currentInput = input();
    const entityId = options.entityId();

    return {
      query: EntityPropertiesDocument,
      client: getGraphqlSoupClient(),
      variables: { input: currentInput! },
      enabled: currentInput !== undefined,
      requestPolicy: 'cache-and-network',
      keepPreviousData: false,
      select: (data) =>
        (mapGraphqlEntityProperties(data, entityId) ?? []).flatMap(
          (property) => {
            try {
              const mapped = soupPropertyToProperty(property);
              return mapped.isMetadata === true
                ? []
                : [
                    options.entityType() === 'INITIATIVE'
                      ? withProjectStatusOptions(mapped)
                      : mapped,
                  ];
            } catch (error) {
              console.warn(
                'Skipping GraphQL property with unsupported type',
                error
              );
              return [];
            }
          }
        ),
    };
  });

  return {
    result,
    isEnabled: () => input() !== undefined,
    refetch: () => result.refetch({ requestPolicy: 'network-only' }),
  };
}

/** Re-read the native property relation, including newly attached values. */
export async function refetchGraphqlInitiativeProperties(
  initiativeId: string
): Promise<void> {
  await getGraphqlSoupClient()
    .query(
      EntityPropertiesDocument,
      { input: buildEntityPropertiesInput('INITIATIVE', initiativeId)! },
      { requestPolicy: 'network-only' }
    )
    .toPromise();
}

export type GraphqlEntityPropertyMutationInput =
  | {
      kind: 'save';
      entityType: EntityType | PropertyTargetEntityType;
      entityId: string;
      property: Property | PropertyDefinitionDomain;
      apiValues: PropertyApiValues;
    }
  | {
      kind: 'add';
      entityType: EntityType | PropertyTargetEntityType;
      entityId: string;
      propertyDefinitionId: string;
    };

export type EntityPropertyMutationDisposition =
  | {
      kind: 'committed';
      property?: SetEntityPropertyMutation['setEntityProperty'];
    }
  | { kind: 'queued'; transactionId: string }
  | { kind: 'permanently-failed'; error: Error };

type SetEntityPropertyArgs = {
  entityType: GraphqlPropertyTargetEntityType;
  entityId: string;
  propertyDefinitionId: string;
  value: SetPropertyValue | null;
  dependencyDelta?: ReturnType<typeof taskDependencyDelta>;
  /** The writer's zone, sent with dates while whole days are on. */
  timeZone?: string;
  optimisticProperty?: ReturnType<typeof buildOptimisticSetEntityProperty>;
  optimisticCache?: Awaited<
    ReturnType<typeof buildOptimisticGroupedPropertyUpdates>
  >;
};

function toGraphqlEntityReference(
  reference: EntityReference
): GraphqlEntityReferenceInput {
  return {
    entityId: reference.entity_id,
    entityType: reference.entity_type,
    specificMessageId: reference.specific_message_id ?? null,
  };
}

export function toGraphqlSetPropertyValue(
  value: SetPropertyValue | null
): GraphqlSetPropertyValue | null {
  if (value === null) return null;
  return match(value)
    .with({ type: 'boolean' }, (v) => ({ boolean: v.value }))
    .with({ type: 'date' }, (v) =>
      v.has_time ? { dateWithTime: v.value } : { date: v.value }
    )
    .with({ type: 'date_range' }, (v) => ({ dateRange: v.value }))
    .with({ type: 'number' }, (v) => ({ number: v.value }))
    .with({ type: 'string' }, (v) => ({ string: v.value }))
    .with({ type: 'select_option' }, (v) => ({ selectOption: v.option_id }))
    .with({ type: 'multi_select_option' }, (v) => ({
      multiSelectOption: v.option_ids,
    }))
    .with({ type: 'entity_reference' }, (v) => ({
      entityReference: toGraphqlEntityReference(v.reference),
    }))
    .with({ type: 'multi_entity_reference' }, (v) => ({
      multiEntityReference: v.references.map(toGraphqlEntityReference),
    }))
    .with({ type: 'link' }, (v) => ({ link: v.url }))
    .with({ type: 'multi_link' }, (v) => ({ multiLink: v.urls }))
    .exhaustive(() => {
      throw new Error(`Unsupported property value type: ${value.type}`);
    });
}

/** Maps a REST property target type onto its GraphQL enum. */
export function toGraphqlPropertyTargetEntityType(
  entityType: EntityType | PropertyTargetEntityType
): GraphqlPropertyTargetEntityType {
  if (entityType === 'TASK') return 'DOCUMENT';
  if (entityType === 'CALENDAR_EVENT') {
    throw new Error('calendar events do not support properties');
  }
  return entityType;
}

function getPropertyDefinitionId(
  property: Property | PropertyDefinitionDomain
): string {
  return isInstantiatedProperty(property)
    ? property.propertyDefinitionId
    : property.id;
}

async function prepareMutationArgs(
  input: GraphqlEntityPropertyMutationInput,
  prepareGrouped?: PrepareGroupedPropertyUpdates
): Promise<SetEntityPropertyArgs> {
  if (input.kind === 'add') {
    return {
      entityType: toGraphqlPropertyTargetEntityType(input.entityType),
      entityId: input.entityId,
      propertyDefinitionId: input.propertyDefinitionId,
      value: null,
    };
  }

  const entityType = toGraphqlPropertyTargetEntityType(input.entityType);
  const propertyDefinitionId = getPropertyDefinitionId(input.property);
  const dependencyDelta = taskDependencyDelta(input.property, input.apiValues);
  const optimisticProperty = buildOptimisticSetEntityProperty(
    input.property,
    input.apiValues,
    { entityType, entityId: input.entityId }
  );
  const optimisticCache: NonNullable<SetEntityPropertyArgs['optimisticCache']> =
    {
      updates: [],
      revalidations: [],
    };
  const host = getGraphqlCacheHost();
  if (host) {
    try {
      if (optimisticProperty) {
        optimisticCache.updates = await buildPropertyAssignmentLinks(
          entityType,
          input.entityId,
          [optimisticProperty],
          host
        );
        // Recover a missing/evicted parent after commit (including offline replay)
        // without ever discovering or refetching unrelated cached pages. A cold
        // parent has no recipe, so the settlement waits for this repair.
        const targetInput = buildEntityPropertiesInput(
          entityType,
          input.entityId
        );
        if (targetInput) {
          optimisticCache.revalidations.push({
            document: EntityPropertiesDocument,
            variables: { input: targetInput },
            onlyOnLinkFailure: true,
          });
        }
      }
      const oldGroupKeys = groupedPropertyKeys(input.property);
      const newGroupKeys = groupedPropertyKeys(input.apiValues);
      const dateChange =
        input.apiValues.valueType === 'DATE'
          ? {
              from:
                'value' in input.property &&
                input.property.value instanceof Date
                  ? input.property.value
                  : null,
              to: input.apiValues.value,
            }
          : undefined;
      const grouped = await (
        prepareGrouped ?? createGroupedPropertyPreparation(host)
      )({
        entityId: input.entityId,
        propertyDefinitionId,
        oldGroupKeys: oldGroupKeys ?? [],
        newGroupKeys: newGroupKeys ?? [],
        ...(dateChange && { dateChange }),
        revalidateOnly:
          oldGroupKeys === undefined || newGroupKeys === undefined,
      });
      // Link the assignment before moving its owning row between groups.
      optimisticCache.updates.push(...grouped.updates);
      optimisticCache.revalidations.push(...grouped.revalidations);
    } catch (error) {
      console.warn('Failed to build property Soup optimism', error);
    }
  }

  return {
    entityType: toGraphqlPropertyTargetEntityType(input.entityType),
    entityId: input.entityId,
    propertyDefinitionId: getPropertyDefinitionId(input.property),
    dependencyDelta,
    value: propertyValueToApi(input.apiValues, input.property.isMultiSelect),
    timeZone:
      input.apiValues.valueType === 'DATE'
        ? wholeDayZone(wholeDayDates())
        : undefined,
    optimisticProperty,
    optimisticCache,
  };
}

function mutationDisposition(
  result: OperationResult<
    SetEntityPropertyMutation,
    SetEntityPropertyMutationVariables
  >
): EntityPropertyMutationDisposition {
  const disposition = optimisticMutationDispositionOf(result);
  if (disposition?.kind === 'queued') return disposition;
  if (disposition?.kind === 'permanently-failed') return disposition;
  if (disposition?.kind === 'committed') {
    return {
      kind: 'committed',
      property: disposition.data?.setEntityProperty,
    };
  }
  if (result.error) {
    return { kind: 'permanently-failed', error: result.error };
  }
  if (!result.data) {
    return {
      kind: 'permanently-failed',
      error: new Error('setEntityProperty mutation returned no data'),
    };
  }
  return { kind: 'committed', property: result.data.setEntityProperty };
}

const ENTITY_PROPERTY_OPTIMISTIC_UUID_NAMESPACE =
  '1697e6bc-0d9a-4dd2-bc3f-bd33bcb6f607';

/** Stable coalescing UUID for one absolute entity-property value slot. */
export function entityPropertyOptimisticMutationUuid(args: {
  entityType: GraphqlPropertyTargetEntityType;
  entityId: string;
  propertyDefinitionId: string;
}): string {
  return uuidv5(
    JSON.stringify([
      'setEntityProperty',
      args.entityType,
      args.entityId,
      args.propertyDefinitionId,
    ]),
    ENTITY_PROPERTY_OPTIMISTIC_UUID_NAMESPACE
  );
}

/** Adds whose request is still in flight, by the property slot they fill. */
const pendingAdds = new Map<string, Promise<unknown>>();

/** A save goes out after this even if an add of its property is unanswered. */
const ADD_HOLD_LIMIT_MS = 30_000;

function entityPropertySlot(input: GraphqlEntityPropertyMutationInput): string {
  return entityPropertyOptimisticMutationUuid({
    entityType: toGraphqlPropertyTargetEntityType(input.entityType),
    entityId: input.entityId,
    propertyDefinitionId:
      input.kind === 'add'
        ? input.propertyDefinitionId
        : getPropertyDefinitionId(input.property),
  });
}

/**
 * Sends an add, which writes an empty value, and holds saves of the same
 * property until it is answered: one sent meanwhile could reach the server
 * first and be cleared by the add.
 */
async function sendAdd<T>(slot: string, send: () => Promise<T>): Promise<T> {
  let release = () => {};
  const answered = new Promise<void>((resolve) => {
    release = resolve;
  });
  // A property can be added again while an earlier add is unanswered, so a
  // save waits for all of them.
  const unanswered = Promise.all([pendingAdds.get(slot), answered]);
  pendingAdds.set(slot, unanswered);

  const forget = async () => {
    await unanswered;
    if (pendingAdds.get(slot) === unanswered) pendingAdds.delete(slot);
  };
  fireAndForget(forget(), 'entity-properties');

  try {
    return await send();
  } finally {
    release();
  }
}

type AddHold = { slot: string; deadline: number };

async function holdForAdds({ slot, deadline }: AddHold): Promise<void> {
  while (pendingAdds.has(slot)) {
    const remaining = deadline - Date.now();
    if (remaining <= 0) return;
    await Promise.race([
      pendingAdds.get(slot),
      new Promise((resolve) => setTimeout(resolve, remaining)),
    ]);
  }
}

type EntityPropertyExecution = Parameters<
  UrqlMutationExecutor<
    SetEntityPropertyMutation,
    SetEntityPropertyMutationVariables,
    GraphqlEntityPropertyMutationInput
  >
>[0];

async function executeGraphqlEntityPropertyMutation(
  execution: EntityPropertyExecution,
  onEnqueued?: () => void,
  prepareGrouped?: PrepareGroupedPropertyUpdates,
  authorizationEpoch = cacheSessionGeneration.capture()
) {
  const { input } = execution;
  const send = (hold?: AddHold) =>
    sendEntityPropertyMutation(
      execution,
      onEnqueued,
      prepareGrouped,
      authorizationEpoch,
      hold
    );
  const slot = entityPropertySlot(input);
  if (input.kind === 'add') return sendAdd(slot, () => send());

  const hold = { slot, deadline: Date.now() + ADD_HOLD_LIMIT_MS };
  await holdForAdds(hold);
  return send(hold);
}

async function sendEntityPropertyMutation(
  { client, mutation, input, context }: EntityPropertyExecution,
  onEnqueued: (() => void) | undefined,
  prepareGrouped: PrepareGroupedPropertyUpdates | undefined,
  authorizationEpoch: ReturnType<typeof cacheSessionGeneration.capture>,
  hold: AddHold | undefined
) {
  const args = await prepareMutationArgs(input, prepareGrouped);
  // Deltas are independent commands; slot coalescing would discard earlier additions.
  const mutationUuid = args.dependencyDelta
    ? crypto.randomUUID()
    : entityPropertyOptimisticMutationUuid(args);
  // Preparing awaits the cache, and an add can start meanwhile.
  if (hold) await holdForAdds(hold);

  const variables: SetEntityPropertyMutationVariables = {
    input: {
      entityType: args.entityType,
      entityId: args.entityId,
      propertyDefinitionId: args.propertyDefinitionId,
      value: args.dependencyDelta
        ? null
        : toGraphqlSetPropertyValue(args.value),
      ...args.dependencyDelta,
      ...(args.timeZone && { timeZone: args.timeZone }),
    },
  };

  const sendLegacy = () =>
    client
      .mutation(mutation, variables, {
        ...context,
        ...(args.optimisticProperty
          ? optimisticMutationContext(
              { setEntityProperty: args.optimisticProperty },
              {
                ...args.optimisticCache,
                authorizationEpoch,
                uuid: mutationUuid,
                onEnqueued,
              }
            )
          : {}),
      })
      .toPromise();
  const taskProperty =
    (input.entityType === 'TASK' || input.entityType === 'DOCUMENT') &&
    isTaskDependencyProperty(args.propertyDefinitionId);
  let mutationResult: OperationResult<
    SetEntityPropertyMutation,
    SetEntityPropertyMutationVariables
  >;
  if (taskProperty && args.optimisticProperty) {
    const result = await client
      .mutation(SetTaskPropertyDocument, variables, {
        ...context,
        ...optimisticMutationContext(
          { setTaskProperty: { property: args.optimisticProperty } },
          {
            ...args.optimisticCache,
            taskDependencyRecipe: taskDependencyRecipe(
              input.entityId,
              args.optimisticProperty,
              args.dependencyDelta
            ),
            authorizationEpoch,
            uuid: mutationUuid,
            onEnqueued,
          }
        ),
      })
      .toPromise();
    if (
      result.data?.setTaskProperty.effectsComplete === false &&
      cacheSessionGeneration.isCurrent(authorizationEpoch)
    ) {
      await repairTaskDependencies(client, input.entityId);
    }
    mutationResult = {
      ...result,
      data: result.data
        ? { setEntityProperty: result.data.setTaskProperty.property }
        : undefined,
    };
  } else {
    mutationResult = await sendLegacy();
  }
  const disposition = mutationDisposition(mutationResult);
  if (
    disposition.kind === 'queued' &&
    mutationResult.data == null &&
    args.optimisticProperty &&
    cacheSessionGeneration.isCurrent(authorizationEpoch)
  ) {
    return {
      ...mutationResult,
      data: { setEntityProperty: args.optimisticProperty },
      error: undefined,
    };
  }
  if (disposition.kind !== 'permanently-failed' || mutationResult.error) {
    return mutationResult;
  }
  return {
    ...mutationResult,
    error:
      disposition.error instanceof CombinedError
        ? disposition.error
        : new CombinedError({ networkError: disposition.error }),
  };
}

export type AddEntityPropertyInput = {
  entityType: EntityType | PropertyTargetEntityType;
  entityId: string;
  propertyDefinitionId: string;
};

type GraphqlAddMutationOptions<Context> = {
  onMutate?: (input: AddEntityPropertyInput) => Context | Promise<Context>;
  onSuccess?: (
    input: AddEntityPropertyInput,
    context: Context | undefined
  ) => void | Promise<void>;
  onError?: (
    error: Error,
    input: AddEntityPropertyInput,
    context: Context | undefined
  ) => void | Promise<void>;
  onSettled?: (
    error: Error | null,
    input: AddEntityPropertyInput,
    context: Context | undefined
  ) => void | Promise<void>;
};

/** Creates the callback-driven urql mutation for property attachments. */
export function createGraphqlAddEntityPropertyMutation<Context = void>(
  options: GraphqlAddMutationOptions<Context> = {}
) {
  return createUrqlMutation<
    SetEntityPropertyMutation,
    SetEntityPropertyMutationVariables,
    AddEntityPropertyInput,
    Context
  >(() => ({
    mutation: SetEntityPropertyDocument,
    client: getGraphqlSoupClient(),
    execute: ({ client, mutation, input, context }) =>
      executeGraphqlEntityPropertyMutation({
        client,
        mutation,
        input: { kind: 'add', ...input },
        context,
      }),
    onMutate: options.onMutate,
    onSuccess: (_data, input, context) => options.onSuccess?.(input, context),
    onError: (error, input, context) =>
      options.onError?.(error, input, context),
    onSettled: (_data, error, input, context) =>
      options.onSettled?.(error, input, context),
  }));
}

export type BulkSaveEntityPropertiesInput = {
  properties: Array<{
    entityType: EntityType | PropertyTargetEntityType;
    entityId: string;
    property: Property | PropertyDefinitionDomain;
    apiValues: PropertyApiValues;
  }>;
  /**
   * Runs once every save is accepted locally: written to the cache and queued
   * for the server. Without a cache it runs when the requests finish.
   */
  onAccepted?: () => void;
  /**
   * Shown when the save is rejected, in place of the general failure text.
   * A rejection with a toast of its own, such as a blocked task, keeps it.
   */
  failureMessage?: string;
};

type GraphqlBulkMutationOptions<Context> = {
  onMutate?: (
    input: BulkSaveEntityPropertiesInput
  ) => Context | Promise<Context>;
  onCommitted?: (
    item: BulkSaveEntityPropertiesInput['properties'][number],
    disposition: Extract<
      EntityPropertyMutationDisposition,
      { kind: 'committed' }
    >
  ) => void | Promise<void>;
  onSuccess?: (
    input: BulkSaveEntityPropertiesInput,
    context: Context | undefined
  ) => void | Promise<void>;
  onError?: (
    error: Error,
    input: BulkSaveEntityPropertiesInput,
    context: Context | undefined
  ) => void | Promise<void>;
  onSettled?: (
    error: Error | null,
    input: BulkSaveEntityPropertiesInput,
    context: Context | undefined
  ) => void | Promise<void>;
};

/**
 * Enqueues every optimistic layer before waiting for HTTP, but keeps the bulk
 * lifecycle pending until queued saves commit or permanently fail. Replayed
 * saves retain their submission payload; settlement events carry no response.
 * A queued save can wait minutes behind older writes, so callers that lock
 * their controls release them from the input's `onAccepted`.
 */
export function createGraphqlBulkSaveEntityPropertiesMutation<Context = void>(
  options: GraphqlBulkMutationOptions<Context> = {}
) {
  return createUrqlMutation<
    SetEntityPropertyMutation,
    SetEntityPropertyMutationVariables,
    BulkSaveEntityPropertiesInput,
    Context
  >(() => ({
    mutation: SetEntityPropertyDocument,
    client: getGraphqlSoupClient(),
    execute: async ({ client, mutation, input, context }) => {
      const authorizationEpoch = cacheSessionGeneration.capture();
      let latestResult:
        | OperationResult<
            SetEntityPropertyMutation,
            SetEntityPropertyMutationVariables
          >
        | undefined;
      let permanentError: Error | undefined;

      const pending = [];
      let threw = false;
      const host = getGraphqlCacheHost();
      const prepareGrouped = host
        ? createGroupedPropertyPreparation(host)
        : undefined;
      const settlements = observePropertyMutationSettlements(host);
      try {
        for (const item of input.properties) {
          let acknowledge!: () => void;
          const enqueued = new Promise<void>((resolve) => {
            acknowledge = resolve;
          });
          async function submitSave() {
            try {
              const result = await executeGraphqlEntityPropertyMutation(
                {
                  client,
                  mutation,
                  input: { kind: 'save', ...item },
                  context,
                },
                acknowledge,
                prepareGrouped,
                authorizationEpoch
              );
              acknowledge();
              const disposition = mutationDisposition(result);
              if (disposition.kind === 'queued') {
                await settlements.waitForCommit(disposition.transactionId);
                await options.onCommitted?.(item, { kind: 'committed' });
              } else if (disposition.kind === 'committed') {
                await options.onCommitted?.(item, disposition);
              }
              return { kind: 'result' as const, result };
            } catch (error) {
              threw = true;
              return {
                kind: 'error' as const,
                error:
                  error instanceof Error ? error : new Error(String(error)),
              };
            } finally {
              // Plain clients and failed preparation have no cache acknowledgement.
              acknowledge();
            }
          }
          pending.push(submitSave());
          // Preserve layer ordering for relation recipes, not HTTP completion.
          await enqueued;
        }
        // A save that threw this early was never written or queued.
        if (!threw) input.onAccepted?.();
        for (const settled of await Promise.all(pending)) {
          if (settled.kind === 'error') {
            permanentError ??= settled.error;
            continue;
          }
          latestResult = settled.result;
          const disposition = mutationDisposition(latestResult);
          if (disposition.kind === 'permanently-failed') {
            permanentError ??= disposition.error;
          }
        }
      } finally {
        settlements.dispose();
      }

      if (!latestResult && permanentError) throw permanentError;
      if (!latestResult) {
        throw new Error(
          'bulk property mutation requires at least one property'
        );
      }
      if (!permanentError) return latestResult;

      return {
        ...latestResult,
        error:
          permanentError instanceof CombinedError
            ? permanentError
            : new CombinedError({ networkError: permanentError }),
      };
    },
    onMutate: options.onMutate,
    onSuccess: (_data, input, context) => options.onSuccess?.(input, context),
    onError: (error, input, context) =>
      options.onError?.(error, input, context),
    onSettled: (_data, error, input, context) =>
      options.onSettled?.(error, input, context),
  }));
}

/** Maps one entity's GraphQL query result to the shared Soup property shape. */
export function mapGraphqlEntityProperties(
  data: EntityPropertiesQuery | undefined,
  entityId: string
): SoupProperty[] | undefined {
  const entity = data?.user?.soupEntity;
  if (entity === undefined) return undefined;
  if (entity?.id !== entityId) return mapGraphqlProperties([]);
  const taskProperties =
    entity.__typename === 'GraphqlSoupDocument'
      ? entity.taskDependencies?.properties
      : undefined;
  return taskProperties
    ? mapGraphqlProperties(entity.properties, taskProperties)
    : mapGraphqlProperties(entity.properties);
}
