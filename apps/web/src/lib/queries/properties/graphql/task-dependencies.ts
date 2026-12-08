import { catchToResult } from '@core/util/result';
import type { TaskDependencyRecipe } from '@graphql-cache/authority.generated';
import {
  readRecordsByKeys,
  selectRecords,
} from '@graphql-cache/exchange/record-selection';
import type { CacheHost } from '@graphql-cache/host/types';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry } from '@macro-inc/observability';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type {
  Property,
  PropertyApiValues,
  PropertyDefinitionDomain,
} from '@property/types';
import type { SoupPropertyFieldsFragment } from '@service-storage/graphql/generated/graphql';
import {
  RepairTaskDependenciesDocument,
  TaskDependencyAccessDocument,
  TaskDependencyStateFieldsFragmentDoc,
} from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import type { Client } from '@urql/core';
import { buildGraphqlEntitiesSoupInput } from '../../soup/graphql/entity-input';

const DEPENDS_ON = SYSTEM_PROPERTY_IDS.DEPENDS_ON;
const BLOCKING = SYSTEM_PROPERTY_IDS.BLOCKING;
const STATUS = SYSTEM_PROPERTY_IDS.STATUS;

export function isTaskDependencyProperty(definitionId: string): boolean {
  return (
    definitionId === DEPENDS_ON ||
    definitionId === BLOCKING ||
    definitionId === STATUS
  );
}

/** Snapshot the user's additions/removals before any asynchronous preparation. */
export function taskDependencyDelta(
  property: Property | PropertyDefinitionDomain,
  values: PropertyApiValues
) {
  const id =
    'propertyDefinitionId' in property
      ? property.propertyDefinitionId
      : property.id;
  if ((id !== DEPENDS_ON && id !== BLOCKING) || values.valueType !== 'ENTITY')
    return;
  const before = new Set(
    property.valueType === 'ENTITY' && 'value' in property
      ? (property.value?.map((reference) => reference.entity_id) ?? [])
      : []
  );
  const after = new Set(
    values.refs?.map((reference) => reference.entity_id) ?? []
  );
  return {
    addIds: [...after].filter((id) => !before.has(id)),
    removeIds: [...before].filter((id) => !after.has(id)),
  };
}
function references(
  property: SoupPropertyFieldsFragment | undefined
): string[] {
  const value = property?.value;
  if (value?.__typename !== 'GraphqlEntityReferencePropertyValue') return [];
  return value.references.map((reference) => reference.entityId);
}

/** Author only the replacement assignment; the engine rebases reciprocal effects. */
export function taskDependencyRecipe(
  taskId: string,
  property: SoupPropertyFieldsFragment,
  delta?: ReturnType<typeof taskDependencyDelta>
): TaskDependencyRecipe {
  const definition = property.propertyDefinitionId;
  if (definition === DEPENDS_ON) {
    return {
      taskId,
      change: delta
        ? { kind: 'dependsOnDelta', ...delta }
        : { kind: 'dependsOn', targetIds: references(property) },
    };
  }
  if (definition === BLOCKING) {
    return {
      taskId,
      change: delta
        ? { kind: 'blockingDelta', ...delta }
        : { kind: 'blocking', targetIds: references(property) },
    };
  }
  if (definition !== STATUS)
    throw new TypeError('unsupported task dependency property');
  return {
    taskId,
    change: {
      kind: 'status',
      optionIds:
        property.value?.__typename === 'GraphqlSelectOptionPropertyValue'
          ? property.value.optionIds
          : [],
    },
  };
}

/** Resolve the first known open blocker for a rejected completion's recovery action. */
export async function readFirstOpenBlocker(
  host: CacheHost | undefined,
  taskId: string
): Promise<string | undefined> {
  if (!host?.readRecordsByKeys) return undefined;
  const selected = await catchToResult(
    async () =>
      await readRecordsByKeys(
        host,
        selectRecords(TaskDependencyStateFieldsFragmentDoc),
        [`GraphqlTaskDependencyState:${taskId}`]
      )
  );
  if (selected.isErr()) return undefined;
  return selected.value.records[0]?.record.openBlockerIds[0];
}

/** A failed effects read never turns a confirmed write into a reported write failure. */
export async function repairTaskDependencies(
  client: Client,
  taskId: string
): Promise<void> {
  const repair = await catchToResult(
    async () =>
      await client
        .query(
          RepairTaskDependenciesDocument,
          {
            input: { entityType: 'DOCUMENT', entityId: taskId },
          },
          { requestPolicy: 'network-only' }
        )
        .toPromise()
  );
  const error = repair.isErr() ? repair.error : repair.value.error;
  if (error)
    Telemetry.error(error, {
      surface: 'task-dependencies',
      'entity.id': taskId,
    });
}

/** Failure-only diagnosis: name a submitted task only through a fresh authorized read. */
export async function readUneditableDependencyTask(
  taskIds: readonly string[],
  generation: string
): Promise<string | undefined> {
  // Historical removals can exceed the write limit. Bound optional diagnosis, not the save itself.
  const diagnosticIds = [...new Set(taskIds)].slice(0, 1024);
  const trace = Telemetry.captureContext();
  for (let offset = 0; offset < diagnosticIds.length; offset += 32) {
    if (!cacheSessionGeneration.isCurrent(generation)) return;
    const batchIds = diagnosticIds.slice(offset, offset + 32);
    const input = buildGraphqlEntitiesSoupInput(
      batchIds.map((entityId) => ({ entityType: 'DOCUMENT', entityId }))
    );
    if (!input) continue;
    const result = await trace.run(() =>
      getGraphqlSoupClient()
        .query(
          TaskDependencyAccessDocument,
          { input },
          { requestPolicy: 'network-only' }
        )
        .toPromise()
    );
    if (!cacheSessionGeneration.isCurrent(generation) || result.error) return;
    const task = result.data?.user?.soup.items.find(
      (item) =>
        item.__typename === 'GraphqlSoupDocument' &&
        batchIds.includes(item.id) &&
        item.viewerPermission?.__typename === 'GraphqlAccessLevelPermission' &&
        item.viewerPermission.accessLevel !== 'EDIT' &&
        item.viewerPermission.accessLevel !== 'OWNER'
    );
    if (task?.__typename === 'GraphqlSoupDocument') {
      return task.displayName || task.documentName || undefined;
    }
  }
}
