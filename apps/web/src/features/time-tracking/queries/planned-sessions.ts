import { useCurrentDay } from '@core/signal/currentDay';
import { isTaskEntity, type TaskEntityWithProperties } from '@entity';
import type { OptimisticResponse } from '@graphql-cache/exchange/optimistic';
import {
  type CacheHost,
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
  LoggedTimeCacheWriteDocument,
  LoggedTimeDocument,
  type LoggedTimeQuery,
  LogPlannedSessionDocument,
  type LogPlannedSessionMutation,
  type PlannedSessionFieldsFragment,
  PlannedSessionFieldsFragmentDoc,
  PlannedSessionsCacheWriteDocument,
  PlannedSessionsDocument,
  type PlannedSessionsQuery,
  PlanTimeDocument,
  type PlanTimeMutation,
  type SoupItemPreviewFieldsFragment,
  SoupItemPreviewFieldsFragmentDoc,
  TaskPlannedSessionsCacheWriteDocument,
  type TaskPlannedSessionsCacheWriteQuery,
  TaskPlannedSessionsDocument,
  type TaskPlannedSessionsQuery,
  TaskPlannedSessionsWithoutFromCacheWriteDocument,
  TaskPlannedSessionsWithoutFromDocument,
  type TaskPlannedSessionsWithoutFromQuery,
  type TimeEntryFieldsFragment,
  UpdatePlannedSessionDocument,
  type UpdatePlannedSessionMutation,
} from '@service-storage/graphql/generated/graphql';
import {
  type Client,
  type CombinedError,
  getOperationName,
  stringifyDocument,
  type TypedDocumentNode,
} from '@urql/core';
import { type Accessor, createEffect, createSignal } from 'solid-js';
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
  type TimeLoggedHost,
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
/** A session's identity and span: what removing it or listing it again needs. */
export type PlannedSessionSpan = Pick<
  PlannedSession,
  'id' | 'taskId' | 'startsAt' | 'endsAt'
>;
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

const FROM_REFUSED =
  /Unknown argument ["']from["'] on field ["']taskPlannedSessions["']/;

/**
 * Whether the server is from before a task's sessions were read from a day,
 * and refused the whole document for passing one, before running it.
 */
function refusesFrom(error: CombinedError | null): boolean {
  return (
    error?.graphQLErrors.some(({ message }) => FROM_REFUSED.test(message)) ??
    false
  );
}

/**
 * The viewer's sessions on a task from the start of today, earliest first, 50
 * at most: the next one is always among them. The read moves on to the new day
 * at midnight, so it stays the list the writes patch. A server from before
 * `from` refuses it: the task's sessions are then read without `from`, and
 * those that ended before today are left out here instead.
 */
export function createTaskPlannedSessionsQuery(
  taskId: Accessor<string | undefined>,
  client: Accessor<Client>
) {
  const today = useCurrentDay();
  const [withoutFrom, setWithoutFrom] = createSignal(false);
  const query = createLiveQuery(
    TaskPlannedSessionsDocument,
    () => {
      const id = taskId();
      return id && !withoutFrom()
        ? taskSessionsVariables(id, today())
        : undefined;
    },
    () => ({
      client: client(),
      requestPolicy: 'cache-and-network',
      select: (data: TaskPlannedSessionsQuery) => data.user.taskPlannedSessions,
    })
  );
  const earlier = createLiveQuery(
    TaskPlannedSessionsWithoutFromDocument,
    () => {
      const id = taskId();
      return id && withoutFrom() ? { taskId: id } : undefined;
    },
    () => ({
      client: client(),
      requestPolicy: 'cache-and-network',
      select: (data: TaskPlannedSessionsWithoutFromQuery) =>
        data.user.taskPlannedSessions,
    })
  );
  createEffect(() => {
    if (refusesFrom(query.error)) setWithoutFrom(true);
  });
  const read = () => (withoutFrom() ? earlier : query);
  return {
    sessions: (): readonly PlannedSession[] => {
      const current = read();
      if (current.isPending) return [];
      const sessions = serverSnapshot(current.data?.sessions ?? []);
      if (!withoutFrom()) return sessions;
      const from = taskPlansFrom(today());
      return sessions.filter((session) => listedFrom(session, from));
    },
    nextCursor: (): string | undefined => {
      const current = read();
      return current.isPending
        ? undefined
        : (current.data?.nextCursor ?? undefined);
    },
    pending: () => read().isPending,
    failed: () => read().isError && read().data === undefined,
    refetch: () => read().refetch({ requestPolicy: 'network-only' }),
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

/**
 * A task's cached lists: the one read from today, and the one read from a
 * server from before `from`, which the read leaves sessions before today out
 * of. A write patches both with the same rule.
 */
function taskSessionLists(taskId: string, now: Date) {
  return [
    select(TaskPlannedSessionsDocument, taskSessionsVariables(taskId, now))
      .field('user')
      .field('taskPlannedSessions')
      .field('sessions'),
    select(TaskPlannedSessionsWithoutFromDocument, { taskId })
      .field('user')
      .field('taskPlannedSessions')
      .field('sessions'),
  ];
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
      ? taskSessionLists(session.taskId, now).map((list) =>
          update(list, prependUnique(identity))
        )
      : []),
  ];
}

/**
 * Patches that move a session between the windows of its old and new spans,
 * and onto or off its task's list when the move crosses the list's start.
 */
export function moveSessionUpdates(
  session: { id: string; taskId: string; startsAt: string; endsAt: string },
  next: { startsAt: string; endsAt: string },
  now: Date
): OptimisticUpdate[] {
  const identity = sessionIdentity(session.id);
  const before = windowsOfSpan(session);
  const after = windowsOfSpan(next);
  const outside = (windows: SessionWindow[]) => (window: SessionWindow) =>
    !windows.some((other) => sameWindow(other, window));
  const from = taskPlansFrom(now);
  const listedAfter = listedFrom(next, from);
  return [
    ...before
      .filter(outside(after))
      .map((window) => update(windowSessions(window), remove(identity))),
    ...after
      .filter(outside(before))
      .map((window) => update(windowSessions(window), prependUnique(identity))),
    ...(listedFrom(session, from) === listedAfter
      ? []
      : taskSessionLists(session.taskId, now).map((list) =>
          update(list, listedAfter ? prependUnique(identity) : remove(identity))
        )),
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
    ...taskSessionLists(session.taskId, now).map((list) =>
      update(list, remove(identity))
    ),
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
  host: TimeLoggedHost | undefined,
  taskId: string
): Promise<boolean> {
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
  const taskCached = await taskCachedForLists(dependencies.host, args.taskId);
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
  const clock = dependencies.now?.() ?? new Date();
  const now = clock.toISOString();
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
      updates: moveSessionUpdates(session, next, clock),
    }
  ).toPromise();
  return timeWriteResult(result);
}

/** Remove one's own session; its block leaves at once. */
export async function removePlannedSession(
  args: { session: PlannedSessionSpan },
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
    taskCachedForLists(host, session.taskId),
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

/** The cache whose lists a timer write's reply edits. */
export type TimerListsHost = Pick<
  CacheHost,
  'readQuery' | 'readRecordsByKeys' | 'writeQuery'
>;

/**
 * What a timer write's reply says it saved: an entry, the session it
 * replaced, and the session a start planned again (Undo on a switch).
 */
export type StoppedTimerReply = {
  entry: { id: string; taskId: string; date: string } | null;
  replacedSessionId: string | null;
  restoredSession?: PlannedSessionSpan | null;
};

/**
 * Edit one cached read through its identity-only document. A read the cache
 * does not hold is left to read the server when it mounts, and an edit that
 * changes nothing writes nothing.
 */
async function editCachedList<
  TData,
  TVariables extends Record<string, unknown>,
>(
  host: TimerListsHost,
  generation: string,
  document: TypedDocumentNode<TData, TVariables>,
  variables: TVariables,
  edit: (data: TData) => TData | undefined
): Promise<void> {
  const query = stringifyDocument(document);
  const operationName = getOperationName(document);
  const read = await host.readQuery({
    query,
    operationName,
    variables,
    priority: 'user-visible',
  });
  if (read.kind !== 'hit') return;
  // The generated document defines the normalized cache result's shape.
  const data = edit(read.data as TData);
  if (!data) return;
  await host.writeQuery({ generation, query, operationName, variables, data });
}

type TaskList =
  TaskPlannedSessionsCacheWriteQuery['user']['taskPlannedSessions'];

/** Edit both of a task's cached lists, as `taskSessionLists` patches them. */
async function editTaskLists(
  host: TimerListsHost,
  generation: string,
  taskId: string,
  now: Date,
  edit: (list: TaskList) => TaskList | undefined
): Promise<void> {
  const edited = <T extends { user: { taskPlannedSessions: TaskList } }>(
    data: T
  ): T | undefined => {
    const taskPlannedSessions = edit(data.user.taskPlannedSessions);
    return (
      taskPlannedSessions && {
        ...data,
        user: { ...data.user, taskPlannedSessions },
      }
    );
  };
  await Promise.all([
    editCachedList(
      host,
      generation,
      TaskPlannedSessionsCacheWriteDocument,
      taskSessionsVariables(taskId, now),
      edited
    ),
    editCachedList(
      host,
      generation,
      TaskPlannedSessionsWithoutFromCacheWriteDocument,
      { taskId },
      edited
    ),
  ]);
}

function withSession<T extends { sessions: { id: string }[] }>(
  list: T,
  id: string
): T | undefined {
  if (list.sessions.some((session) => session.id === id)) return undefined;
  return {
    ...list,
    sessions: [sessionIdentity(id), ...list.sessions],
  };
}

function withoutSession<T extends { sessions: { id: string }[] }>(
  list: T,
  id: string
): T | undefined {
  if (!list.sessions.some((session) => session.id === id)) return undefined;
  return {
    ...list,
    sessions: list.sessions.filter((session) => session.id !== id),
  };
}

async function listLoggedEntry(
  host: TimerListsHost,
  generation: string,
  entry: NonNullable<StoppedTimerReply['entry']>
): Promise<void> {
  const taskCached = await taskCachedForLists(host, entry.taskId);
  await editCachedList(
    host,
    generation,
    LoggedTimeCacheWriteDocument,
    { input: loggedTimeInput(windowOfDay(entry.date)) },
    (data) => {
      const logged = data.user.loggedTime;
      const entryListed = logged.entries.some(({ id }) => id === entry.id);
      const taskListed =
        !taskCached || logged.tasks.some(({ id }) => id === entry.taskId);
      if (entryListed && taskListed) return undefined;
      return {
        user: {
          ...data.user,
          loggedTime: {
            ...logged,
            entries: entryListed
              ? logged.entries
              : [
                  { __typename: ENTRY_TYPENAME, id: entry.id } as const,
                  ...logged.entries,
                ],
            tasks: taskListed
              ? logged.tasks
              : [
                  { __typename: TASK_TYPENAME, id: entry.taskId } as const,
                  ...logged.tasks,
                ],
          },
        },
      };
    }
  );
}

async function unlistSession(
  host: TimerListsHost,
  generation: string,
  id: string,
  now: Date
): Promise<void> {
  const { records } = await readRecordsByKeys<PlannedSession>(
    host,
    selectRecords(PlannedSessionFieldsFragmentDoc),
    [`${SESSION_TYPENAME}:${id}`]
  );
  const session = records[0]?.record;
  // A session the cache does not hold is on no cached list.
  if (!session) return;
  await Promise.all([
    ...windowsOfSpan(session).map((window) =>
      editCachedList(
        host,
        generation,
        PlannedSessionsCacheWriteDocument,
        { input: plannedSessionsInput(window) },
        (data) => {
          const plannedSessions = withoutSession(data.user.plannedSessions, id);
          return plannedSessions && { user: { ...data.user, plannedSessions } };
        }
      )
    ),
    editTaskLists(host, generation, session.taskId, now, (list) =>
      withoutSession(list, id)
    ),
  ]);
}

const sameInstant = (a: string, b: string) => Date.parse(a) === Date.parse(b);

/**
 * List a session a start planned again on every cached read of its span and
 * task, as planning it does. The start's reply carries only its id and span,
 * so a session whose record the cache no longer holds, or holds at another
 * span (moved elsewhere before the switch), is left to the push.
 */
async function relistSession(
  host: TimerListsHost,
  generation: string,
  session: PlannedSessionSpan,
  now: Date
): Promise<void> {
  const { records } = await readRecordsByKeys<PlannedSession>(
    host,
    selectRecords(PlannedSessionFieldsFragmentDoc),
    [`${SESSION_TYPENAME}:${session.id}`]
  );
  const cached = records[0]?.record;
  if (
    !cached ||
    !sameInstant(cached.startsAt, session.startsAt) ||
    !sameInstant(cached.endsAt, session.endsAt)
  )
    return;
  await Promise.all([
    ...windowsOfSpan(session).map((window) =>
      editCachedList(
        host,
        generation,
        PlannedSessionsCacheWriteDocument,
        { input: plannedSessionsInput(window) },
        (data) => {
          const plannedSessions = withSession(
            data.user.plannedSessions,
            session.id
          );
          return plannedSessions && { user: { ...data.user, plannedSessions } };
        }
      )
    ),
    listedFrom(session, taskPlansFrom(now))
      ? editTaskLists(host, generation, session.taskId, now, (list) =>
          withSession(list, session.id)
        )
      : undefined,
  ]);
}

/**
 * Show a stopped timer's entry as logged time on its day and take the session
 * it replaced off every cached read, as logging that session does; put a
 * session a start planned again back on them. A timer
 * write is not queued, so it has no optimistic updates to carry this: the
 * reply names the session only once the server has answered. `generation` is
 * the cache session the reply was written into. A failure leaves the lists to
 * the push that reads them again.
 */
export async function cacheStoppedTimer(
  host: TimerListsHost,
  stopped: StoppedTimerReply,
  generation: unknown,
  now: Date
): Promise<void> {
  if (typeof generation !== 'string') return;
  const { entry, replacedSessionId, restoredSession } = stopped;
  try {
    await Promise.all([
      entry ? listLoggedEntry(host, generation, entry) : undefined,
      replacedSessionId
        ? unlistSession(host, generation, replacedSessionId, now)
        : undefined,
    ]);
    // After the unlist: both can edit the same window or task list.
    if (restoredSession)
      await relistSession(host, generation, restoredSession, now);
  } catch (error) {
    console.warn('Stopped timer cache update failed', error);
  }
}
