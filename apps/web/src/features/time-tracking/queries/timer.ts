import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/normalized-cache-exchange';
import { createLiveQuery } from '@graphql-cache/solid/create-live-query';
import {
  DiscardTimerDocument,
  RunningTimerDocument,
  type RunningTimerQuery,
  StartTimerDocument,
  type StartTimerMutation,
  StopTimerDocument,
  type StopTimerMutation,
  type TimeTrackingFieldsFragment,
} from '@service-storage/graphql/generated/graphql';
import type { Client, OperationResult } from '@urql/core';
import { err, ok, type Result } from 'neverthrow';
import { type Accessor, createSignal } from 'solid-js';
import { authoritativeWriteResult, type TimeWriteResult } from './write-result';

/** The viewer's running timer with the task it times, or null when none runs. */
export type RunningTimer = NonNullable<
  TimeTrackingFieldsFragment['runningTimer']
>;

/** The server's clock in a reply, and when this device received the reply. */
export type ServerClockReading = { serverNow: string; receivedAt: number };

function timeTrackingOf(data: RunningTimerQuery): TimeTrackingFieldsFragment {
  return data.user.timeTracking;
}

/**
 * Whether the server sent `result` in reply to this page's request just now.
 * The normalized cache hands the same data out again later (a re-read when
 * another tab writes it, a replay marked stale), and its `serverNow` is then
 * as old as the reply it was stored from.
 */
function isServerReply(result: OperationResult): boolean {
  const source = normalizedCacheResultMetadata(result)?.source;
  return (source === undefined || source === 'live-network') && !result.stale;
}

/**
 * The viewer's running timer, read through the GraphQL cache and refreshed
 * from the server when it mounts. Timer writes replace it from their reply.
 * `serverClock` is the server's time in the latest reply to this page's own
 * read, taken as it arrives; a cached copy says nothing about the current time.
 */
export function createRunningTimerQuery(
  enabled: Accessor<boolean>,
  client: Accessor<Client>
) {
  const [serverClock, setServerClock] = createSignal<ServerClockReading>();
  const query = createLiveQuery(
    RunningTimerDocument,
    () => (enabled() ? {} : undefined),
    () => ({
      client: client(),
      requestPolicy: 'cache-and-network',
      select: timeTrackingOf,
      onResult: (result) => {
        const serverNow = result.data?.user.timeTracking.serverNow;
        if (serverNow && isServerReply(result)) {
          setServerClock({ serverNow, receivedAt: Date.now() });
        }
      },
    })
  );
  return {
    timer: (): RunningTimer | undefined =>
      query.isPending ? undefined : (query.data?.runningTimer ?? undefined),
    serverClock,
    pending: () => query.isPending,
    refetch: () => query.refetch({ requestPolicy: 'network-only' }),
  };
}

/** The IANA zone of this device, whose calendar day a timer's entry takes. */
function deviceTimeZone(): string | undefined {
  return Intl.DateTimeFormat().resolvedOptions().timeZone || undefined;
}

/** The GraphQL client a timer write goes through. */
export type TimerDependencies = { client: Client };

/**
 * The viewer's running timer as the server holds it now. Reads past the live
 * projection and every request in flight, whose promise can settle on a copy
 * from before the write.
 */
export async function readRunningTimer(
  dependencies: TimerDependencies
): Promise<Result<RunningTimer | undefined, Error>> {
  const result = await dependencies.client
    .query(RunningTimerDocument, {}, { requestPolicy: 'network-only' })
    .toPromise();
  if (result.error) return err(result.error);
  if (!result.data) return err(new Error('time tracking returned no data'));
  return ok(timeTrackingOf(result.data).runningTimer ?? undefined);
}

/**
 * Start timing a task. A timer running on another task stops and saves its
 * entry in the same step (`stoppedEntry`). Not queued offline: the server's
 * clock decides the start. `startedAt` restores an earlier start (Undo).
 * The timer keeps `id`, so a caller can recognize it without the reply.
 */
export async function startTimer(
  args: { id: string; taskId: string; startedAt?: string },
  dependencies: TimerDependencies
): Promise<TimeWriteResult<StartTimerMutation['startTimer']>> {
  const { client } = dependencies;
  const result = await client
    .mutation(StartTimerDocument, {
      input: {
        id: args.id,
        taskId: args.taskId,
        timeZone: deviceTimeZone(),
        startedAt: args.startedAt,
      },
    })
    .toPromise();
  return authoritativeWriteResult(result, (data) => data.startTimer);
}

/**
 * Stop the viewer's timer and save its entry. A timer past the limit is
 * refused (`over-limit`) until `endedAt` or `logAll` says what to log.
 * A timer another device stopped returns the entry it saved.
 */
export async function stopTimer(
  args: { timerId: string; endedAt?: string; logAll?: boolean },
  dependencies: TimerDependencies
): Promise<TimeWriteResult<StopTimerMutation['stopTimer']>> {
  const { client } = dependencies;
  const result = await client
    .mutation(StopTimerDocument, {
      input: {
        timerId: args.timerId,
        timeZone: deviceTimeZone(),
        endedAt: args.endedAt,
        logAll: args.logAll,
      },
    })
    .toPromise();
  return authoritativeWriteResult(result, (data) => data.stopTimer);
}

/** Discard the viewer's timer without saving anything. */
export async function discardTimer(
  args: { timerId: string },
  dependencies: TimerDependencies
): Promise<TimeWriteResult<null>> {
  const { client } = dependencies;
  const result = await client
    .mutation(DiscardTimerDocument, { timerId: args.timerId })
    .toPromise();
  return authoritativeWriteResult(result, () => null);
}
