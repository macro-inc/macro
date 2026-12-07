import { soupPropertyToProperty } from '@entity/extractors-property/property-helpers';
import { createLiveQuery } from '@graphql-cache/solid/create-live-query';
import { Telemetry } from '@macro-inc/observability';
import { isCurrentQueryAccount } from '@queries/auth/account-scope';
import { taskPolicyChange } from '@queries/properties/task-policy-changes';
import {
  TaskDependenciesDocument,
  TaskDependencyStatesDocument,
} from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlSoupClient,
  mapGraphqlProperties,
} from '@service-storage/graphql-soup';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  indexArray,
  on,
  onCleanup,
} from 'solid-js';
import { validate as validateUuid } from 'uuid';
import {
  type DependencyMember,
  openDependentMembers,
  statusOf,
} from '../core/task-dependencies';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';

/** Task detail reads share the normalized dependency record used by list rows. */
export function createTaskDependencyQuery(taskId: Accessor<string>) {
  const [policyRefreshPaused, setPolicyRefreshPaused] = createSignal(false);
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  const query = createLiveQuery(
    TaskDependenciesDocument,
    () =>
      taskId()
        ? {
            input: { entityType: 'DOCUMENT' as const, entityId: taskId() },
          }
        : undefined,
    () => ({
      client: getGraphqlSoupClient(),
      enabled: !policyRefreshPaused(),
      requestPolicy: 'cache-and-network',
      keepPreviousData: false,
      select: (data) => {
        const entity = data.user.soupEntity;
        return entity?.__typename === 'GraphqlSoupDocument' ? entity : null;
      },
    })
  );
  createEffect(
    on(
      taskPolicyChange,
      (change) => {
        if (!isCurrentQueryAccount(change) || !taskId()) return;
        // Release every shared primary subscription before reading again, so
        // urql cannot join the refresh onto a request sent before the write.
        setPolicyRefreshPaused(true);
        queueMicrotask(() => {
          // Release this reader's pause even if its current session changed.
          if (!disposed) setPolicyRefreshPaused(false);
        });
      },
      { defer: true }
    )
  );
  return query;
}

/** Search pages hydrate facts in bounded batches, not one request per task row. */
export function createTaskDependencyStatesSource(
  taskIds: Accessor<readonly string[]>
) {
  const chunks = createMemo<string[][]>((previous) => {
    const ids = [...new Set(taskIds().filter(validateUuid))];
    const chunks: string[][] = [];
    for (let index = 0; index < ids.length; index += 500) {
      const chunk = ids.slice(index, index + 500);
      const prior = previous[chunks.length];
      // Stable sealed batches must not resend their query when a page appends.
      if (
        prior?.length === chunk.length &&
        prior.every((id, index) => id === chunk[index])
      ) {
        chunks.push(prior);
      } else {
        chunks.push(chunk);
      }
    }
    return chunks;
  }, []);
  const queries = indexArray(chunks, (ids) =>
    createLiveQuery(
      TaskDependencyStatesDocument,
      () => ({ taskIds: ids() }),
      () => ({
        client: getGraphqlSoupClient(),
        requestPolicy: 'cache-and-network',
        keepPreviousData: false,
      })
    )
  );
  const states = createMemo(
    () =>
      new Map(
        queries().flatMap((query) =>
          (query.error
            ? []
            : (query.data?.user.taskDependencyStates ?? [])
          ).map((state) => [state.id, state] as const)
        )
      )
  );
  return {
    states,
    pending: () => queries().some((query) => query.isLoading),
    error: () => queries().find((query) => query.error)?.error,
    refresh: async () => {
      await Promise.all(queries().map((query) => query.refetch()));
    },
  };
}
/** One normalized primary record and bounded, authorized related-state batches. */
export function createTaskDependencyModel(
  taskId: Accessor<string>,
  direction?: 'blockers' | 'dependents'
) {
  const query = createTaskDependencyQuery(taskId);
  const [retrying, setRetrying] = createSignal(false);
  const state = () => (query.error ? undefined : query.data?.taskDependencies);
  const references = (definitionId: string) => {
    const value = state()?.properties.find(
      (property) => property.propertyDefinitionId === definitionId
    )?.value;
    return value?.__typename === 'GraphqlEntityReferencePropertyValue'
      ? value.references
      : [];
  };
  const related = createTaskDependencyStatesSource(() => {
    const ids: string[] = [];
    if (direction !== 'dependents') {
      ids.push(
        ...references(SYSTEM_PROPERTY_IDS.DEPENDS_ON)
          .filter((reference) =>
            state()?.visibleBlockerIds.includes(reference.entityId)
          )
          .map((reference) => reference.entityId)
      );
    }
    if (direction !== 'blockers') {
      ids.push(
        ...references(SYSTEM_PROPERTY_IDS.BLOCKING).map(
          (reference) => reference.entityId
        )
      );
    }
    return ids;
  });
  const createMembers = (definitionId: string) =>
    createMemo<DependencyMember[]>((previous) => {
      const next = references(definitionId).map((reference) => {
        const visible =
          definitionId === SYSTEM_PROPERTY_IDS.DEPENDS_ON
            ? !!state()?.visibleBlockerIds.includes(reference.entityId)
            : related.states().has(reference.entityId);
        const target = visible
          ? related.states().get(reference.entityId)
          : undefined;
        const member = {
          id: reference.entityId,
          visible,
          factsKnown: !!target,
          statusId: target ? statusOf(target.properties) : undefined,
          blocked: target?.isBlocked,
        };
        const prior = previous.find((item) => item.id === member.id);
        return prior &&
          prior.visible === member.visible &&
          prior.factsKnown === member.factsKnown &&
          prior.statusId === member.statusId &&
          prior.blocked === member.blocked
          ? prior
          : member;
      });
      return next.length === previous.length &&
        next.every((member, index) => member === previous[index])
        ? previous
        : next;
    }, []);
  const blockers = createMembers(SYSTEM_PROPERTY_IDS.DEPENDS_ON);
  const dependents = createMembers(SYSTEM_PROPERTY_IDS.BLOCKING);
  const statusId = () => statusOf(state()?.properties ?? []);
  const properties = createMemo(() =>
    mapGraphqlProperties(state()?.properties ?? []).map(soupPropertyToProperty)
  );
  return {
    state,
    properties,
    statusId,
    blockers,
    blocking: () => openDependentMembers(dependents(), statusId()),
    pending: () => !!taskId() && (query.isLoading || related.pending()),
    retrying,
    error: () => query.error || related.error() || retrying(),
    refresh: async () => {
      if (retrying()) return;
      const primaryFailed = !!query.error;
      const relatedFailed = !!related.error();
      const parent = Telemetry.captureContext();
      setRetrying(true);
      try {
        if (primaryFailed) await query.refetch();
        if (relatedFailed) await parent.run(() => related.refresh());
      } finally {
        setRetrying(false);
      }
    },
  };
}
