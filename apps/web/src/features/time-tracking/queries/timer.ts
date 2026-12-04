import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/normalized-cache-exchange';
import { createLiveQuery } from '@graphql-cache/solid/create-live-query';
import {
  DiscardTimerDocument,
  RunningTimerDocument,
  type RunningTimerQuery,
  StartTimerDocument,
  type StartTimerMutation,
  StartTimerWithoutSessionDocument,
  StopTimerDocument,
  type StopTimerMutation,
  StopTimerWithoutSessionDocument,
  type TimeTrackingFieldsFragment,
} from '@service-storage/graphql/generated/graphql';
import type { AnyVariables, Client, OperationResult } from '@urql/core';
import { err, ok, type Result } from 'neverthrow';
import { type Accessor, createSignal } from 'solid-js';
import {
  cacheStoppedTimer,
  type StoppedTimerReply,
  type TimerListsHost,
} from './planned-sessions';
import { authoritativeWriteResult, type TimeWriteResult } from './write-result';

/**
 * A planned session a switch's stopped timer replaced, as the start's reply
 * gave it; Undo on that switch plans it again.
 */
export type ReplacedSession = NonNullable<
  StartTimerMutation['startTimer']['stoppedReplacedSession']
>;

/** The viewer's running timer with the task it times, or null when none runs. */
export type RunningTimer = NonNullable<
  TimeTrackingFieldsFragment['runningTimer']
>;

/**
 * The server's clock in a reply, and this device's time when the server read
 * it: halfway through the request when its start is known, else on arrival.
 */
export type ServerClockReading = { serverNow: string; readAt: number };

/**
 * A reply slower than this says too little about the current time: its
 * request likely waited out a frozen page or a sleeping device.
 */
const MAX_CLOCK_ROUND_TRIP_MS = 10_000;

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

/** The server's clock in a reply that arrived just now, if it is usable. */
function clockReading(
  result: OperationResult<RunningTimerQuery>
): ServerClockReading | undefined {
  const serverNow = result.data?.user.timeTracking.serverNow;
  if (!serverNow) return undefined;
  const receivedAt = Date.now();
  const metadata = normalizedCacheResultMetadata(result);
  const requestedAt =
    metadata?.source === 'live-network' ? metadata.requestedAt : undefined;
  if (requestedAt === undefined) return { serverNow, readAt: receivedAt };
  if (receivedAt - requestedAt > MAX_CLOCK_ROUND_TRIP_MS) return undefined;
  return { serverNow, readAt: (requestedAt + receivedAt) / 2 };
}

/** What this page has heard from the server about its running timer. */
type ServerReplies = { clock?: ServerClockReading };

/**
 * The viewer's running timer, read through the GraphQL cache and refreshed
 * from the server when it mounts. Timer writes replace it from their reply.
 * `serverClock` is the server's time in the latest usable reply to this
 * page's own read; a cached copy says nothing about the current time.
 * `answered` is whether the server has answered that read, or it failed:
 * until then a cached copy can miss a timer started elsewhere.
 */
export function createRunningTimerQuery(
  enabled: Accessor<boolean>,
  client: Accessor<Client>
) {
  const [replies, setReplies] = createSignal<ServerReplies>();
  const query = createLiveQuery(
    RunningTimerDocument,
    () => (enabled() ? {} : undefined),
    () => ({
      client: client(),
      requestPolicy: 'cache-and-network',
      select: timeTrackingOf,
      onResult: (result) => {
        if (!isServerReply(result)) return;
        const clock = clockReading(result);
        setReplies((previous) => ({ clock: clock ?? previous?.clock }));
      },
    })
  );
  return {
    timer: (): RunningTimer | undefined =>
      query.isPending ? undefined : (query.data?.runningTimer ?? undefined),
    serverClock: () => replies()?.clock,
    answered: () => replies() !== undefined || query.isError,
    refetch: () => query.refetch({ requestPolicy: 'network-only' }),
  };
}

/** The IANA zone of this device, whose calendar day a timer's entry takes. */
function deviceTimeZone(): string | undefined {
  return Intl.DateTimeFormat().resolvedOptions().timeZone || undefined;
}

/**
 * The GraphQL client a timer write goes through, and the cache whose planned
 * and logged lists its reply edits; absent without the normalized cache.
 */
export type TimerDependencies = {
  client: Client;
  host?: TimerListsHost;
  now?: () => Date;
};

const REPLACED_SESSION_REFUSED =
  /(?:Cannot query|Unknown) field ["'](?:stoppedReplacedSession|replacedSessionId)["']/;

/**
 * Whether the server is from before the session a stop replaced was in its
 * replies, and refused the whole document for selecting it, before running it.
 */
function refusesReplacedSession(result: OperationResult): boolean {
  return (
    result.error?.graphQLErrors.some(({ message }) =>
      REPLACED_SESSION_REFUSED.test(message)
    ) ?? false
  );
}

/**
 * Settle a timer write that may have stopped a timer, and list what the stop
 * saved in the cached planned and logged reads.
 */
async function settleStoppingWrite<TData, TOut>(
  result: OperationResult<TData, AnyVariables>,
  select: (data: TData) => TOut,
  stopped: (reply: TOut) => StoppedTimerReply,
  dependencies: TimerDependencies
): Promise<TimeWriteResult<TOut>> {
  const { host } = dependencies;
  const settled = authoritativeWriteResult(result, select);
  const outcome = settled.isOk() ? settled.value : undefined;
  if (host && outcome?.kind === 'committed' && outcome.data !== undefined) {
    await cacheStoppedTimer(
      host,
      stopped(outcome.data),
      result.operation.context.cacheSessionGeneration,
      dependencies.now?.() ?? new Date()
    );
  }
  return settled;
}

/** What a start stopped and, when it restored one, the session it planned again. */
const startStopped =
  (restored: StoppedTimerReply['restoredSession']) =>
  (reply: StartTimerMutation['startTimer']): StoppedTimerReply => ({
    entry: reply.stoppedEntry,
    replacedSessionId: reply.stoppedReplacedSession?.sessionId ?? null,
    restoredSession: restored,
  });

/**
 * Whether a start refused the session it named in `field` before it ran
 * anything: a server older than the field refuses it, and a session it cannot
 * use (removed or logged elsewhere, or one it cannot plan again) is not found.
 */
export function refusesStartSession(
  result: TimeWriteResult<unknown>,
  field: 'plannedSessionId' | 'restoreSession'
): boolean {
  if (result.isOk() || result.error.kind !== 'refused') return false;
  const { code, message } = result.error;
  if (code === undefined) return message.includes(`"${field}"`);
  return code === 'NOT_FOUND' && message === 'planned session not found';
}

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
 * entry in the same step (`stoppedEntry`), or is dropped when it ran under
 * half a minute; the planned session that entry replaced comes back as
 * `stoppedReplacedSession`. Not queued offline: the server's
 * clock decides the start. `startedAt` restores an earlier start (Undo).
 * The timer keeps `id`, so a caller can recognize it without the reply.
 * `plannedSessionId` works from one of the viewer's planned sessions on the
 * task: the entry the timer saves replaces that session. `restoreSession`
 * plans the session a switch replaced again and starts from it (Undo). A
 * stopped timer's entry and replaced session reach the cached lists as
 * `stopTimer`'s do, and a restored session goes back on them.
 */
export async function startTimer(
  args: {
    id: string;
    taskId: string;
    startedAt?: string;
    plannedSessionId?: string;
    restoreSession?: ReplacedSession;
  },
  dependencies: TimerDependencies
): Promise<TimeWriteResult<StartTimerMutation['startTimer']>> {
  const { client } = dependencies;
  const restore = args.restoreSession;
  const restored = restore
    ? {
        id: restore.sessionId,
        taskId: args.taskId,
        startsAt: restore.startsAt,
        endsAt: restore.endsAt,
      }
    : null;
  const variables = {
    input: {
      id: args.id,
      taskId: args.taskId,
      timeZone: deviceTimeZone(),
      startedAt: args.startedAt,
      plannedSessionId: args.plannedSessionId,
      restoreSession: restore && {
        sessionId: restore.sessionId,
        startsAt: restore.startsAt,
        endsAt: restore.endsAt,
      },
    },
  };
  const result = await client
    .mutation(StartTimerDocument, variables)
    .toPromise();
  if (!refusesReplacedSession(result)) {
    return settleStoppingWrite(
      result,
      (data) => data.startTimer,
      startStopped(restored),
      dependencies
    );
  }
  const earlier = await client
    .mutation(StartTimerWithoutSessionDocument, variables)
    .toPromise();
  return settleStoppingWrite(
    earlier,
    (data) => ({ ...data.startTimer, stoppedReplacedSession: null }),
    startStopped(restored),
    dependencies
  );
}

/**
 * Stop the viewer's timer and save its entry; one that ran under half a
 * minute saves none. A timer past the limit is refused (`over-limit`) until
 * `endedAt` or `logAll` says what to log. A timer another device stopped
 * returns the entry it saved. The entry joins the cached logged time of its
 * day, and the planned session it replaced leaves the cached planned reads,
 * once the reply names them.
 */
export async function stopTimer(
  args: { timerId: string; endedAt?: string; logAll?: boolean },
  dependencies: TimerDependencies
): Promise<TimeWriteResult<StopTimerMutation['stopTimer']>> {
  const { client } = dependencies;
  const variables = {
    input: {
      timerId: args.timerId,
      timeZone: deviceTimeZone(),
      endedAt: args.endedAt,
      logAll: args.logAll,
    },
  };
  const result = await client
    .mutation(StopTimerDocument, variables)
    .toPromise();
  if (!refusesReplacedSession(result)) {
    return settleStoppingWrite(
      result,
      (data) => data.stopTimer,
      (reply) => reply,
      dependencies
    );
  }
  const earlier = await client
    .mutation(StopTimerWithoutSessionDocument, variables)
    .toPromise();
  return settleStoppingWrite(
    earlier,
    (data) => ({ ...data.stopTimer, replacedSessionId: null }),
    (reply) => reply,
    dependencies
  );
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
