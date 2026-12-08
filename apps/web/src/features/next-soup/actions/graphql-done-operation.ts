import { scopeChannelNotificationsForEntity } from '@app/features/soup/entity-notifications';
import { isTransientRequestError } from '@core/util/request-error';
import type { EntityData } from '@entity';
import { toNotificationEntity } from '@entity/utils/notification';
import type { NotificationEntityRef } from '@queries/notification/entity-mutations';
import { confirmEntityNotificationsDone } from '@queries/notification/state-cache';
import { CombinedError } from '@urql/core';
import { batch } from 'solid-js';
import {
  executeMarkEntitiesDone,
  executeMarkEntitiesUndone,
  type MarkDoneWriteOutcome,
} from '../utils';
import { applyGraphqlDoneOptimistic } from './graphql-done-optimism';

export type DoneEntityKey = `${EntityData['type']}:${string}`;

export function doneEntityKey(
  entity: Pick<EntityData, 'type' | 'id'>
): DoneEntityKey {
  return `${entity.type}:${entity.id}`;
}

type Receipt = {
  emailIds: string[];
  notificationIds: string[];
};
type Attempt = {
  kind: MarkDoneWriteOutcome['kind'];
  id?: string;
  entity?: EntityData;
  knownNotificationIds: string[];
  rowIds: string[];
  state: 'pending' | 'done' | 'undone' | 'failed' | 'noop';
  displayDone: boolean;
  receipt?: Receipt;
  optimistic: ReturnType<typeof applyGraphqlDoneOptimistic>;
};

type Args = {
  entities: EntityData[];
  emailIds: string[];
  notificationIds: string[];
  notificationIdsByEntity: ReadonlyMap<DoneEntityKey, string[]>;
  notificationEntities: NotificationEntityRef[];
  scopeChannelThreads: boolean;
};

/** The request never reached a server answer (offline, dropped, 5xx). */
function isUnreachable(reason: unknown): boolean {
  return reason instanceof CombinedError && isTransientRequestError(reason);
}

/** Each independently persisted field owns its display intent and exact receipt. */
export function createGraphqlDoneOperation(args: Args) {
  const attempts: Attempt[] = [];
  const add = (
    kind: Attempt['kind'],
    rowIds: string[],
    notificationIds: string[],
    id?: string,
    entity?: EntityData
  ) => {
    attempts.push({
      kind,
      id,
      entity,
      knownNotificationIds: notificationIds,
      rowIds,
      state: 'pending',
      displayDone: true,
      optimistic: applyGraphqlDoneOptimistic({
        entityIds: rowIds,
        notificationIds,
        scopeChannelThreads: args.scopeChannelThreads,
      }),
    });
  };
  batch(() => {
    for (const id of args.emailIds) add('email', [id], [], id);
    const selectiveIds = new Set(args.notificationIds);
    const claimedIds = new Set<string>();
    for (const entity of args.entities) {
      const entityScoped = args.notificationEntities.some(
        (ref) => ref.type === entity.type && ref.id === entity.id
      );
      const notificationIds = (
        args.notificationIdsByEntity.get(doneEntityKey(entity)) ?? []
      ).filter((id) => {
        if (claimedIds.has(id) || (!entityScoped && !selectiveIds.has(id)))
          return false;
        claimedIds.add(id);
        return true;
      });
      if (!entityScoped && notificationIds.length === 0) continue;
      add(
        entityScoped ? 'entity-notifications' : 'notifications',
        entity.type === 'email' ? [] : [entity.id],
        notificationIds,
        undefined,
        entity
      );
    }
  });

  const matches = (
    attempt: Attempt,
    outcome: MarkDoneWriteOutcome,
    replay = false
  ) => {
    if (outcome.kind === 'email')
      return attempt.kind === outcome.kind && attempt.id === outcome.id;
    return (
      attempt.kind === outcome.kind ||
      (replay &&
        outcome.kind === 'notifications' &&
        attempt.kind === 'entity-notifications')
    );
  };
  const hasAccepted = () =>
    attempts.some((attempt) => attempt.receipt !== undefined);
  const failInitial = (attempt: Attempt) => {
    attempt.optimistic.rollback();
    attempt.state = 'failed';
  };
  const apply = (attempt: Attempt, done: boolean) => {
    if (attempt.displayDone === done) return;
    if (done) attempt.optimistic.reapply();
    else attempt.optimistic.applyUndone();
    attempt.displayDone = done;
  };
  const rejectInitial = (
    attempt: Attempt,
    kind: MarkDoneWriteOutcome['kind'],
    reason: unknown,
    unreachable: Attempt[]
  ) => {
    if (kind !== 'entity-notifications' || !isUnreachable(reason)) {
      failInitial(attempt);
      return;
    }
    // The entity write needs a live answer, so it is never queued.
    // Keep the intent and clear the rows this client knows instead.
    if (attempt.knownNotificationIds.length > 0) {
      unreachable.push(attempt);
      return;
    }
    // An email row's own done is its archive. With no known notifications
    // there is nothing this client can clear offline, so nothing failed.
    if (attempt.rowIds.length === 0) {
      attempt.state = 'noop';
      attempt.optimistic.rollback();
      return;
    }
    failInitial(attempt);
  };
  const observeInitial = (
    outcome: MarkDoneWriteOutcome,
    unreachable: Attempt[]
  ) =>
    batch(() => {
      for (const attempt of attempts.filter((attempt) =>
        matches(attempt, outcome)
      )) {
        if (outcome.result.status === 'rejected') {
          rejectInitial(
            attempt,
            outcome.kind,
            outcome.result.reason,
            unreachable
          );
          continue;
        }
        attempt.state = 'done';
        if (outcome.kind === 'email') {
          attempt.receipt = {
            emailIds: [outcome.id],
            notificationIds: [],
          };
        } else {
          let ids: string[];
          if (outcome.kind === 'notifications') {
            const requested = new Set(attempt.knownNotificationIds);
            ids = outcome.result.value.filter((id) => requested.has(id));
          } else {
            const entity = attempt.entity;
            const target = entity && toNotificationEntity(entity);
            let notifications = outcome.result.value.filter(
              (notification) =>
                notification.entity_id === target?.id &&
                notification.entity_type === target?.type
            );
            if (
              entity &&
              args.scopeChannelThreads &&
              (entity.type === 'channel' || entity.type === 'channel_thread')
            )
              notifications = scopeChannelNotificationsForEntity(
                entity,
                notifications
              );
            ids = notifications.map(({ id }) => id);
          }
          // An entity-wide Done changes only rows still open on the server.
          // Known rows it left out were already done there; record that.
          const missed =
            outcome.kind === 'entity-notifications'
              ? attempt.knownNotificationIds.filter((id) => !ids.includes(id))
              : [];
          const confirmed =
            missed.length > 0 && confirmEntityNotificationsDone(missed);
          if (ids.length > 0) {
            attempt.receipt = {
              emailIds: [],
              notificationIds: ids,
            };
          } else if (!confirmed) {
            // No matching receipt justifies neither a hide nor a restoration.
            // Release this attempt even when Undo was never requested: a stale
            // reader might otherwise keep the row hidden indefinitely. A
            // confirmed Done keeps the row hidden: its cached notifications
            // now read done, and there is nothing to undo.
            attempt.state = 'noop';
            attempt.optimistic.rollback();
          }
        }
      }
    });

  /** The ID-scoped write is durably queued, so it replays on reconnect. Its
   * receipt is the known rows, which is also what Undo reverses. */
  const markKnownNotificationsDone = async (unreachable: Attempt[]) => {
    const onWriteSettled = (outcome: MarkDoneWriteOutcome) =>
      batch(() => {
        if (outcome.kind !== 'notifications') return;
        for (const attempt of unreachable) {
          if (attempt.state !== 'pending') continue;
          if (outcome.result.status === 'rejected') {
            failInitial(attempt);
            continue;
          }
          attempt.state = 'done';
          attempt.receipt = {
            emailIds: [],
            notificationIds: attempt.knownNotificationIds,
          };
        }
      });
    await executeMarkEntitiesDone({
      emailIds: [],
      notificationIds: [
        ...new Set(unreachable.flatMap((a) => a.knownNotificationIds)),
      ],
      onWriteSettled,
    });
  };

  const run = async (done: boolean) => {
    const selected = attempts.filter(
      (attempt) =>
        attempt.receipt && attempt.state === (done ? 'undone' : 'done')
    );
    batch(() => {
      for (const attempt of selected) apply(attempt, done);
    });
    if (selected.length === 0) return;
    const pending = new Set(selected);
    const fail = (attempt: Attempt) => {
      apply(attempt, !done);
      attempt.optimistic.releaseGraphql();
    };
    const onWriteSettled = (outcome: MarkDoneWriteOutcome) =>
      batch(() => {
        for (const attempt of selected.filter((attempt) =>
          matches(attempt, outcome, true)
        )) {
          pending.delete(attempt);
          if (outcome.result.status === 'rejected') fail(attempt);
          else {
            attempt.state = done ? 'done' : 'undone';
            // A late Redo acknowledgement must not settle the newer Undo
            // display intent of an Undo pressed while it was in flight.
            if (attempt.displayDone === done)
              attempt.optimistic.settle(attempt.receipt?.notificationIds);
          }
        }
      });
    const receipt = {
      emailIds: selected.flatMap((attempt) => attempt.receipt?.emailIds ?? []),
      notificationIds: [
        ...new Set(
          selected.flatMap((attempt) => attempt.receipt?.notificationIds ?? [])
        ),
      ],
      onWriteSettled,
    };
    try {
      if (done) await executeMarkEntitiesDone(receipt);
      else await executeMarkEntitiesUndone(receipt);
    } finally {
      // Failures before dispatch/reconciliation cannot leave guessed intent.
      // Already acknowledged siblings retain their new state and are skipped
      // when the user retries this Undo/Redo.
      batch(() => {
        for (const attempt of pending) fail(attempt);
      });
    }
  };

  return {
    hasAccepted,
    hasFailures: () => attempts.some(({ state }) => state === 'failed'),
    // Ancillary notification no-ops do not undo an accepted archive.
    hasNoopRows: () =>
      attempts.some(
        ({ state, rowIds }) => state === 'noop' && rowIds.length > 0
      ),
    // A Redo in flight counts the rows it is completing.
    completedCount: () =>
      new Set(
        attempts
          .filter(
            ({ state, receipt, displayDone }) =>
              state === 'done' ||
              (state === 'undone' && receipt !== undefined && displayDone)
          )
          .flatMap(({ rowIds }) => rowIds)
      ).size,
    execute: async () => {
      const unreachable: Attempt[] = [];
      let failure: { error: unknown } | undefined;
      try {
        await executeMarkEntitiesDone({
          emailIds: args.emailIds,
          notificationIds: args.notificationIds,
          notificationEntities: args.notificationEntities,
          onWriteSettled: (outcome) => observeInitial(outcome, unreachable),
        });
      } catch (error) {
        failure = { error };
      }
      if (unreachable.length > 0) {
        try {
          await markKnownNotificationsDone(unreachable);
        } catch (error) {
          failure ??= { error };
        }
      }
      if (!failure) return;
      batch(() => {
        for (const attempt of attempts)
          if (attempt.state === 'pending') failInitial(attempt);
      });
      if (!hasAccepted()) throw failure.error;
    },
    undo: () => run(false),
    redo: () => run(true),
    applyUndone: () =>
      batch(() => {
        // An undone row with a receipt shows as done while its Redo is in flight.
        for (const attempt of attempts)
          if (
            attempt.state === 'pending' ||
            ((attempt.state === 'done' || attempt.state === 'undone') &&
              attempt.receipt)
          )
            apply(attempt, false);
      }),
    reapply: () =>
      batch(() => {
        for (const attempt of attempts)
          if (attempt.state === 'undone' && attempt.receipt)
            apply(attempt, true);
      }),
    settle: () =>
      batch(() => {
        for (const attempt of attempts)
          if (attempt.state === 'done' && attempt.displayDone)
            attempt.optimistic.settle(attempt.receipt?.notificationIds);
      }),
    rollback: () =>
      batch(() => {
        for (const attempt of attempts)
          if (attempt.state === 'pending') failInitial(attempt);
      }),
    releaseGraphql: () =>
      batch(() => {
        for (const attempt of attempts) attempt.optimistic.releaseGraphql();
      }),
  };
}
