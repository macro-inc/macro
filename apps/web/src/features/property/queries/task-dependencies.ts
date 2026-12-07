import { soupPropertyToProperty } from '@entity/extractors-property/property-helpers';
import { createLiveQuery } from '@graphql-cache/solid/create-live-query';
import { Telemetry } from '@macro-inc/observability';
import { isCurrentQueryAccount } from '@queries/auth/account-scope';
import { taskPolicyChange } from '@queries/properties/task-policy-changes';
import {
  EntityPropertiesDocument,
  type TaskDependencyStateFieldsFragment,
  TaskDependencyStatesDocument,
} from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlSoupClient,
  mapGraphqlProperties,
} from '@service-storage/graphql-soup';
import {
  type Accessor,
  createContext,
  createEffect,
  createMemo,
  createSignal,
  indexArray,
  on,
  onCleanup,
  untrack,
  useContext,
} from 'solid-js';
import { validate as validateUuid } from 'uuid';
import {
  type DependencyMember,
  openDependentMembers,
  statusOf,
} from '../core/task-dependencies';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';

/** The fields dependency readers use from a task's dependency query. */
export type TaskDependencyQuery = Pick<
  ReturnType<typeof createOwnTaskDependencyQuery>,
  'data' | 'error' | 'isLoading' | 'refetch'
>;

/**
 * A task host's dependency query, shared with the readers under it. The Soup
 * cache cannot answer `soupEntity` reads, so a reader that started its own
 * query after the host's read finished would read the task again.
 */
export const TaskDependencyQueryContext = createContext<{
  taskId: string;
  query: TaskDependencyQuery;
}>();

/**
 * Task readers share the task's EntityProperties read, which the open task
 * already makes: it carries the task's dependency state and the states of its
 * visible blockers and readable dependents. Under a host that provides the
 * task's query, a reader uses it; otherwise it joins any same-task read in
 * flight, or reads the task.
 */
export function createTaskDependencyQuery(
  taskId: Accessor<string>
): TaskDependencyQuery {
  const host = useContext(TaskDependencyQueryContext);
  const shared = () => !!host && !!taskId() && host.taskId === taskId();
  const own = createOwnTaskDependencyQuery(() => (shared() ? '' : taskId()));
  const pick = () => (shared() && host ? host.query : own);
  return {
    get data() {
      return pick().data;
    },
    get error() {
      return pick().error;
    },
    get isLoading() {
      return pick().isLoading;
    },
    refetch: (...args) => pick().refetch(...args),
  };
}

function createOwnTaskDependencyQuery(taskId: Accessor<string>) {
  const [policyRefreshPaused, setPolicyRefreshPaused] = createSignal(false);
  // The task whose completion policy changed; its readers read it again.
  const [policyRefreshTask, setPolicyRefreshTask] = createSignal<string>();
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  const query = createLiveQuery(
    EntityPropertiesDocument,
    () =>
      taskId()
        ? {
            input: { entityType: 'DOCUMENT' as const, entityId: taskId() },
          }
        : undefined,
    () => ({
      client: getGraphqlSoupClient(),
      enabled: !policyRefreshPaused(),
      requestPolicy:
        policyRefreshTask() === taskId() ? 'cache-and-network' : 'cache-first',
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
        setPolicyRefreshTask(taskId());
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

/**
 * States of a task's related tasks. The task's own read lists its visible
 * blockers and readable dependents; a reference absent from those lists when
 * they arrived belongs to a task the viewer cannot read. Only a reference that
 * appears later, added by a write, is read on its own.
 */
export function createRelatedTaskStates(
  taskId: Accessor<string>,
  query: TaskDependencyQuery,
  ids: Accessor<readonly string[]>
) {
  const listed = createMemo(() => {
    const entity = query.error ? undefined : query.data;
    return new Map<string, TaskDependencyStateFieldsFragment>(
      [...(entity?.blockerTasks ?? []), ...(entity?.dependentTasks ?? [])].map(
        (state) => [state.id, state] as const
      )
    );
  });
  // The references the lists answered for, taken when the lists change.
  const answered = createMemo<{ key: string; ids: ReadonlySet<string> }>(
    (previous) => {
      if (!query.data) return { key: '', ids: new Set() };
      const key = [taskId(), ...[...listed().keys()].sort()].join(' ');
      return previous.key === key
        ? previous
        : { key, ids: new Set(untrack(ids)) };
    },
    { key: '', ids: new Set() }
  );
  const added = createTaskDependencyStatesSource(() =>
    ids().filter((id) => !listed().has(id) && !answered().ids.has(id))
  );
  const states = createMemo(() => {
    const merged = new Map(listed());
    for (const [id, state] of added.states()) merged.set(id, state);
    return merged;
  });
  return {
    states,
    pending: () => added.pending(),
    error: () => added.error(),
    refresh: () => added.refresh(),
  };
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
/** One normalized primary record with its related states from the same read. */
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
  const related = createRelatedTaskStates(taskId, query, () => {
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
