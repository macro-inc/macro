import { isTaskEntity, type TaskEntityWithProperties } from '@entity';
import type { OptimisticResponse } from '@graphql-cache/exchange/optimistic';
import {
  executeOptimisticMutation,
  type OptimisticUpdate,
  prependUnique,
  readRecordsByKeys,
  remove,
  select,
  selectRecords,
  update,
} from '@graphql-cache/index';
import { createLiveQuery } from '@graphql-cache/solid/create-live-query';
import { serverSnapshot } from '@queries/soup/graphql/server-snapshot';
import { graphqlSoupEntity } from '@queries/soup/graphql/soup-entity';
import {
  DeletePlannedSessionDocument,
  type DeletePlannedSessionMutation,
  LoggedTimeDocument,
  type LoggedTimeQuery,
  LogPlannedSessionDocument,
  type LogPlannedSessionMutation,
  type PlannedSessionFieldsFragment,
  PlannedSessionsDocument,
  type PlannedSessionsQuery,
  PlanTimeDocument,
  type PlanTimeMutation,
  type SoupItemPreviewFieldsFragment,
  SoupItemPreviewFieldsFragmentDoc,
  TaskPlannedSessionsDocument,
  type TaskPlannedSessionsQuery,
  type TimeEntryFieldsFragment,
  UpdatePlannedSessionDocument,
  type UpdatePlannedSessionMutation,
} from '@service-storage/graphql/generated/graphql';
import type { Client } from '@urql/core';
import type { Accessor } from 'solid-js';
import { v5 as uuidv5, v7 as uuidv7 } from 'uuid';
import { localDay } from '../core/entry-days';
import { listedFrom, taskPlansFrom } from '../core/planned-days';
import {
  loggedTimeInput,
  plannedSessionsInput,
  type SessionWindow,
  sameWindow,
  windowOfDay,
  windowsOfSpan,
} from '../core/session-windows';
import {
  logTimeUpdates,
  optimisticEntry,
  optimisticTask,
  readCachedTimeTask,
  type TimeWriteDependencies,
} from './time-entries';
import { type TimeWriteResult, timeWriteResult } from './write-result';

const TASK_TYPENAME = 'GraphqlSoupDocument';
const SESSION_TYPENAME = 'GraphqlPlannedSession';
const ENTRY_TYPENAME = 'GraphqlTimeEntry';

/** Namespace of the queue keys that let a newer move of a session replace an older one. */
const SESSION_WRITE_UUID_NAMESPACE = '0b8f3c52-7d0e-4a8e-9c1f-2f6d5a4e7b13';

/** One of the viewer's planned sessions, as every list and reply selects it. */
export type PlannedSession = PlannedSessionFieldsFragment;
/** A session's task, with the fields the Soup lists select. */
export type PlannedSessionTask = NonNullable<PlannedSession['task']>;
/** One of the viewer's entries the logged-time read lists. */
export type LoggedTimeEntry = TimeEntryFieldsFragment;
/** A logged entry's task, matched to it by `taskId`. */
export type LoggedTimeTask =
  LoggedTimeQuery['user']['loggedTime']['tasks'][number];

/**
 * The task entity a session or entry is on, as the Tasks list maps it, or
 * undefined when the viewer can no longer see it.
 */
export function sessionTaskEntity(
  task: PlannedSessionTask | LoggedTimeTask | null | undefined
): TaskEntityWithProperties | undefined {
  if (!task) return undefined;
  const entity = graphqlSoupEntity(serverSnapshot(task));
  return entity && isTaskEntity(entity) ? entity : undefined;
}

/**
 * The viewer's sessions overlapping one window, read through the GraphQL
 * cache and refreshed from the server when it mounts. Writes patch it in
 * place, so it re-reads only on a realtime hint or a reconnect.
 */
export function createPlannedSessionsQuery(
  window: Accessor<SessionWindow | undefined>,
  client: Accessor<Client>
) {
  const query = createLiveQuery(
    PlannedSessionsDocument,
    () => {
      const current = window();
      return current ? { input: plannedSessionsInput(current) } : undefined;
    },
    () => ({
      client: client(),
      requestPolicy: 'cache-and-network',
      select: (data: PlannedSessionsQuery) => data.user.plannedSessions,
    })
  );
  return {
    sessions: (): readonly PlannedSession[] =>
      query.isPending ? [] : serverSnapshot(query.data?.sessions ?? []),
    /** False when the window held more sessions than one read returns. */
    complete: () => query.isPending || query.data?.complete !== false,
    /** No answer yet, so an empty list cannot say the window has no sessions. */
    pending: () => query.isPending,
    /** The read failed with nothing to show, as before the server had the field. */
    failed: () => query.isError && query.data === undefined,
    refetch: () => query.refetch({ requestPolicy: 'network-only' }),
  };
}

/**
 * The viewer's own entries over one window's days, with their tasks. Only
 * entries with a start and an end take a place on a time grid.
 */
export function createLoggedTimeQuery(
  window: Accessor<SessionWindow | undefined>,
  client: Accessor<Client>
) {
  const query = createLiveQuery(
    LoggedTimeDocument,
    () => {
      const current = window();
      return current ? { input: loggedTimeInput(current) } : undefined;
    },
    () => ({
      client: client(),
      requestPolicy: 'cache-and-network',
      select: (data: LoggedTimeQuery) => data.user.loggedTime,
    })
  );
  return {
    entries: (): readonly LoggedTimeEntry[] =>
      query.isPending ? [] : serverSnapshot(query.data?.entries ?? []),
    tasks: (): readonly LoggedTimeTask[] =>
      query.isPending ? [] : serverSnapshot(query.data?.tasks ?? []),
    complete: () => query.isPending || query.data?.complete !== false,
    pending: () => query.isPending,
    failed: () => query.isError && query.data === undefined,
    refetch: () => query.refetch({ requestPolicy: 'network-only' }),
  };
}

/**
 * The viewer's sessions on a task from the start of today, earliest first, 50
 * at most: the next one is always among them.
 */
export function createTaskPlannedSessionsQuery(
  taskId: Accessor<string | undefined>,
  client: Accessor<Client>
) {
  const query = createLiveQuery(
    TaskPlannedSessionsDocument,
    () => {
      const id = taskId();
      return id ? taskSessionsVariables(id, new Date()) : undefined;
    },
    () => ({
      client: client(),
      requestPolicy: 'cache-and-network',
      select: (data: TaskPlannedSessionsQuery) => data.user.taskPlannedSessions,
    })
  );
  return {
    sessions: (): readonly PlannedSession[] =>
      query.isPending ? [] : serverSnapshot(query.data?.sessions ?? []),
    nextCursor: (): string | undefined =>
      query.isPending ? undefined : (query.data?.nextCursor ?? undefined),
    pending: () => query.isPending,
    failed: () => query.isError && query.data === undefined,
    refetch: () => query.refetch({ requestPolicy: 'network-only' }),
  };
}

function windowSessions(window: SessionWindow) {
  return select(PlannedSessionsDocument, {
    input: plannedSessionsInput(window),
  })
    .field('user')
    .field('plannedSessions')
    .field('sessions');
}

function taskSessionsVariables(taskId: string, now: Date) {
  return { taskId, from: taskPlansFrom(now).toISOString() };
}

function taskSessions(taskId: string, now: Date) {
  return select(TaskPlannedSessionsDocument, taskSessionsVariables(taskId, now))
    .field('user')
    .field('taskPlannedSessions')
    .field('sessions');
}

function loggedWindow(window: SessionWindow) {
  return select(LoggedTimeDocument, { input: loggedTimeInput(window) })
    .field('user')
    .field('loggedTime');
}

const sessionIdentity = (id: string) =>
  ({ __typename: SESSION_TYPENAME, id }) as const;

/**
 * Patches that list a new session in every cached read it belongs to: the
 * windows its span overlaps and its task's list, unless it ended before the
 * list starts. A read the cache does not hold is skipped; it reads the
 * session from the server when it mounts.
 */
export function planTimeUpdates(
  session: {
    id: string;
    taskId: string;
    startsAt: string;
    endsAt: string;
  },
  now: Date
): OptimisticUpdate[] {
  const identity = sessionIdentity(session.id);
  return [
    ...windowsOfSpan(session).map((window) =>
      update(windowSessions(window), prependUnique(identity))
    ),
    ...(listedFrom(session, taskPlansFrom(now))
      ? [update(taskSessions(session.taskId, now), prependUnique(identity))]
      : []),
  ];
}

/** Patches that move a session between the windows of its old and new spans. */
export function moveSessionUpdates(
  session: { id: string; startsAt: string; endsAt: string },
  next: { startsAt: string; endsAt: string }
): OptimisticUpdate[] {
  const identity = sessionIdentity(session.id);
  const before = windowsOfSpan(session);
  const after = windowsOfSpan(next);
  const outside = (windows: SessionWindow[]) => (window: SessionWindow) =>
    !windows.some((other) => sameWindow(other, window));
  return [
    ...before
      .filter(outside(after))
      .map((window) => update(windowSessions(window), remove(identity))),
    ...after
      .filter(outside(before))
      .map((window) => update(windowSessions(window), prependUnique(identity))),
  ];
}

/** Patches that take a session out of every cached read that lists it. */
export function removeSessionUpdates(
  session: {
    id: string;
    taskId: string;
    startsAt: string;
    endsAt: string;
  },
  now: Date
): OptimisticUpdate[] {
  const identity = sessionIdentity(session.id);
  return [
    ...windowsOfSpan(session).map((window) =>
      update(windowSessions(window), remove(identity))
    ),
    update(taskSessions(session.taskId, now), remove(identity)),
  ];
}

/**
 * Patches that turn a logged session into an entry on the calendar: off the
 * planned reads, onto the logged-time window of its day, with its task when
 * the cache holds the task's list fields to link.
 */
export function logSessionUpdates(
  session: { id: string; taskId: string; startsAt: string; endsAt: string },
  day: string,
  taskCached: boolean,
  now: Date
): OptimisticUpdate[] {
  const logged = loggedWindow(windowOfDay(day));
  return [
    ...removeSessionUpdates(session, now),
    update(
      logged.field('entries'),
      prependUnique({ __typename: ENTRY_TYPENAME, id: session.id })
    ),
    ...(taskCached
      ? [
          update(
            logged.field('tasks'),
            prependUnique({ __typename: TASK_TYPENAME, id: session.taskId })
          ),
        ]
      : []),
  ];
}

/** Queue key of a session's move: a newer move of the same session replaces an older queued one. */
export function plannedSessionMoveUuid(sessionId: string): string {
  return uuidv5(
    JSON.stringify(['updatePlannedSession', sessionId]),
    SESSION_WRITE_UUID_NAMESPACE
  );
}

/** Queue key of logging a session; a replay logs it once. */
export function plannedSessionLogUuid(sessionId: string): string {
  return uuidv5(
    JSON.stringify(['logPlannedSession', sessionId]),
    SESSION_WRITE_UUID_NAMESPACE
  );
}

/**
 * Whether the cache holds the task with every field a session's task selects,
 * so a new session can link it instead of waiting for the reply's copy.
 */
async function taskCachedForLists(
  dependencies: TimeWriteDependencies,
  taskId: string
): Promise<boolean> {
  const { host } = dependencies;
  if (!host) return false;
  try {
    const { records } = await readRecordsByKeys<SoupItemPreviewFieldsFragment>(
      host,
      selectRecords(SoupItemPreviewFieldsFragmentDoc),
      [`${TASK_TYPENAME}:${taskId}`]
    );
    return records.length > 0;
  } catch (error) {
    console.warn('Planned session task read failed', error);
    return false;
  }
}

const minutesBetween = (startsAt: Date, endsAt: Date) =>
  Math.round((endsAt.getTime() - startsAt.getTime()) / 60_000);

/** An instant to the minute, as the server keeps it. */
const toMinute = (moment: Date) =>
  new Date(Math.floor(moment.getTime() / 60_000) * 60_000);

/**
 * Plan work on a task over a span. The block shows at once; offline, the
 * write waits in the durable queue. The session's id is chosen here and sent,
 * so a replay plans once.
 */
export async function planTime(
  args: { taskId: string; startsAt: Date; endsAt: Date; id?: string },
  dependencies: TimeWriteDependencies
): Promise<TimeWriteResult> {
  const { client } = dependencies;
  const id = args.id ?? uuidv7();
  const clock = dependencies.now?.() ?? new Date();
  const now = clock.toISOString();
  const startsAt = toMinute(args.startsAt);
  const endsAt = toMinute(args.endsAt);
  const span = {
    id,
    taskId: args.taskId,
    startsAt: startsAt.toISOString(),
    endsAt: endsAt.toISOString(),
  };
  const taskCached = await taskCachedForLists(dependencies, args.taskId);
  const optimisticData: OptimisticResponse<PlanTimeMutation> = {
    planTime: {
      session: {
        __typename: SESSION_TYPENAME,
        ...span,
        minutes: minutesBetween(startsAt, endsAt),
        createdAt: now,
        updatedAt: now,
        task: taskCached
          ? { __typename: TASK_TYPENAME, id: args.taskId }
          : null,
      },
    },
  };
  const result = await executeOptimisticMutation(
    client,
    PlanTimeDocument,
    { input: span },
    optimisticData,
    { uuid: id, updates: planTimeUpdates(span, clock) }
  ).toPromise();
  return timeWriteResult(result);
}

/** Move or resize one's own session to a new span, as the block now stands. */
export async function movePlannedSession(
  args: { session: PlannedSession; startsAt: Date; endsAt: Date },
  dependencies: TimeWriteDependencies
): Promise<TimeWriteResult> {
  const { client } = dependencies;
  const { session } = args;
  const now = (dependencies.now?.() ?? new Date()).toISOString();
  const startsAt = toMinute(args.startsAt);
  const endsAt = toMinute(args.endsAt);
  const next = {
    startsAt: startsAt.toISOString(),
    endsAt: endsAt.toISOString(),
  };
  const optimisticData: OptimisticResponse<UpdatePlannedSessionMutation> = {
    updatePlannedSession: {
      session: {
        __typename: SESSION_TYPENAME,
        id: session.id,
        ...next,
        minutes: minutesBetween(startsAt, endsAt),
        updatedAt: now,
      },
    },
  };
  const result = await executeOptimisticMutation(
    client,
    UpdatePlannedSessionDocument,
    { input: { id: session.id, ...next } },
    optimisticData,
    {
      uuid: plannedSessionMoveUuid(session.id),
      updates: moveSessionUpdates(session, next),
    }
  ).toPromise();
  return timeWriteResult(result);
}

/** Remove one's own session; its block leaves at once. */
export async function removePlannedSession(
  args: { session: PlannedSession },
  dependencies: TimeWriteDependencies
): Promise<TimeWriteResult> {
  const { client } = dependencies;
  const { session } = args;
  const clock = dependencies.now?.() ?? new Date();
  const optimisticData: OptimisticResponse<DeletePlannedSessionMutation> = {
    deletePlannedSession: { deletedSessionId: session.id },
  };
  const result = await executeOptimisticMutation(
    client,
    DeletePlannedSessionDocument,
    { input: { id: session.id, taskId: session.taskId } },
    optimisticData,
    {
      uuid: crypto.randomUUID(),
      updates: removeSessionUpdates(session, clock),
    }
  ).toPromise();
  return timeWriteResult(result);
}

/**
 * Log one's own started session as an entry of the same span, dated by its
 * start on this device. The block takes the logged look and the task's Time
 * logged moves at once; the entry keeps the session's id, so a replay logs it
 * once.
 */
export async function logPlannedSession(
  args: { session: PlannedSession; userId: string; timeZone: string },
  dependencies: TimeWriteDependencies
): Promise<TimeWriteResult> {
  const { client, host } = dependencies;
  const { session } = args;
  const clock = dependencies.now?.() ?? new Date();
  const now = clock.toISOString();
  const date = localDay(new Date(session.startsAt));
  const [cached, taskCached] = await Promise.all([
    readCachedTimeTask(host, session.taskId),
    taskCachedForLists(dependencies, session.taskId),
  ]);
  const optimisticData: OptimisticResponse<LogPlannedSessionMutation> = {
    logPlannedSession: {
      entry: optimisticEntry({
        id: session.id,
        taskId: session.taskId,
        userId: args.userId,
        values: {
          date,
          minutes: session.minutes,
          note: null,
          startedAt: session.startsAt,
          endedAt: session.endsAt,
        },
        now,
      }),
      replacedSessionId: session.id,
      ...withTask(optimisticTask(cached, session.minutes)),
    },
  };
  const result = await executeOptimisticMutation(
    client,
    LogPlannedSessionDocument,
    { input: { id: session.id, timeZone: args.timeZone } },
    optimisticData,
    {
      uuid: plannedSessionLogUuid(session.id),
      updates: [
        ...logSessionUpdates(session, date, taskCached, clock),
        ...logTimeUpdates(cached, session.taskId, { id: session.id, date }),
      ],
    }
  ).toPromise();
  return timeWriteResult(result);
}

function withTask(task: ReturnType<typeof optimisticTask>) {
  return task ? { task } : {};
}
