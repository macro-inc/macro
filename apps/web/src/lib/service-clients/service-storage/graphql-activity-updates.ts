import type { Client, Operation, OperationResult } from '@urql/core';
import { Kind } from 'graphql';
import {
  type ActivityInvalidation,
  revalidateActivityQueries,
} from '../../queries/activity/push-registry';
import type { ActivityUpdatesSubscription } from './graphql/generated/graphql';

export const ACTIVITY_PUSH_DEBOUNCE_MS = 300;
export const ACTIVITY_PUSH_JITTER_MS = 700;

/**
 * A push only tells mounted activity queries to refetch; no reader takes
 * pushed events from the cache. A bulk upload or delete sends one
 * push per item to everyone with access to the folder.
 */
export function isActivityUpdatesSubscription(operation: Operation): boolean {
  return operation.query.definitions.some(
    (definition) =>
      definition.kind === Kind.OPERATION_DEFINITION &&
      definition.name?.value === 'ActivityUpdates'
  );
}

type ActivityPatch = NonNullable<
  ActivityUpdatesSubscription['activityUpdates']
>;

/**
 * Adds a push to the pending refresh. A recorded row names its entity. A
 * purge names the entities the viewer knew (possibly none, which refreshes
 * only feeds); one without ids refreshes every activity query.
 */
function mergeInvalidation(
  pending: ActivityInvalidation,
  patch: ActivityPatch
): ActivityInvalidation {
  if (pending === null) return null;
  if (patch.__typename === 'GraphqlActivityEvent') {
    return new Set([...pending, patch.entityId]);
  }
  if (patch.entityIds == null) return null;
  return new Set([...pending, ...patch.entityIds]);
}

/** Coalesces pushes and reconnect recovery for this connection's mounted queries. */
export function createActivityUpdatesHandler(
  client: Pick<Client, 'query' | 'subscription'>
) {
  let pending: ActivityInvalidation = new Set<string>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let disposed = false;
  let running = false;
  let dirty = false;
  const flush = async () => {
    timer = undefined;
    if (disposed || running || document.hidden || !dirty) return;
    running = true;
    dirty = false;
    const entities = pending;
    pending = new Set();
    try {
      await revalidateActivityQueries(client, entities);
    } finally {
      running = false;
      if (dirty) schedule();
    }
  };
  const schedule = () => {
    if (disposed || timer !== undefined || running || !dirty) return;
    timer = setTimeout(
      flush,
      ACTIVITY_PUSH_DEBOUNCE_MS + Math.random() * ACTIVITY_PUSH_JITTER_MS
    );
  };
  const visible = () => {
    if (!document.hidden) schedule();
  };
  document.addEventListener('visibilitychange', visible);
  return {
    onResult(result: OperationResult<ActivityUpdatesSubscription>) {
      if (disposed || result.error) return;
      const patch = result.data?.activityUpdates;
      if (!patch) return;
      pending = mergeInvalidation(pending, patch);
      dirty = true;
      schedule();
    },
    reconnect() {
      if (disposed) return;
      pending = null;
      dirty = true;
      schedule();
    },
    dispose() {
      disposed = true;
      if (timer !== undefined) clearTimeout(timer);
      document.removeEventListener('visibilitychange', visible);
      pending = new Set();
      dirty = false;
    },
  };
}
