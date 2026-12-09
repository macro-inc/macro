import type { Client, Operation, OperationResult } from '@urql/core';
import { Kind } from 'graphql';
import {
  type ActivityInvalidation,
  revalidateActivityQueries,
} from '../../queries/activity/push-registry';
import type {
  ActivityEventFieldsFragment,
  ActivityUpdatesSubscription,
} from './graphql/generated/graphql';

export const ACTIVITY_PUSH_DEBOUNCE_MS = 300;
export const ACTIVITY_PUSH_JITTER_MS = 700;

/**
 * A push hands mounted activity queries the events it carried, coalesced;
 * each decides whether to show them or read again. A bulk upload or delete
 * sends one push per item to everyone with access to the folder.
 */
export function isActivityUpdatesSubscription(operation: Operation): boolean {
  return operation.query.definitions.some(
    (definition) =>
      definition.kind === Kind.OPERATION_DEFINITION &&
      definition.name?.value === 'ActivityUpdates'
  );
}

/** Coalesces pushes and reconnect recovery for this connection's mounted queries. */
export function createActivityUpdatesHandler(
  client: Pick<Client, 'query' | 'subscription'>
) {
  let pending: ActivityInvalidation = new Set<string>();
  let events: ActivityEventFieldsFragment[] = [];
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
    const pushed = events;
    pending = new Set();
    events = [];
    try {
      await revalidateActivityQueries(client, entities, pushed);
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
      if (patch.__typename === 'GraphqlActivityEvent' && pending !== null) {
        pending = new Set([...pending, patch.entityId]);
        events.push(patch);
      } else {
        pending = null;
        events = [];
      }
      dirty = true;
      schedule();
    },
    reconnect() {
      if (disposed) return;
      pending = null;
      events = [];
      dirty = true;
      schedule();
    },
    dispose() {
      disposed = true;
      if (timer !== undefined) clearTimeout(timer);
      document.removeEventListener('visibilitychange', visible);
      pending = new Set();
      events = [];
      dirty = false;
    },
  };
}
