import { beginInteraction } from '@app/observability/flow';
import { err } from 'neverthrow';
import { type Accessor, createMemo } from 'solid-js';
import {
  type TimeTrackingCapabilities,
  useTimeTracking,
} from '../context/time-tracking-context';
import {
  type LoggedBlock as CoreLoggedBlock,
  loggedBlocksInRange,
  readsStaleAfter,
  sessionsInRange,
} from '../core/session-range';
import {
  type SessionWindow,
  sameWindow,
  sessionWindows,
} from '../core/session-windows';
import {
  createLoggedTimeQuery,
  createPlannedSessionsQuery,
  createTaskPlannedSessionsQuery,
  type LoggedTimeEntry,
  type LoggedTimeTask,
  logPlannedSession,
  movePlannedSession,
  type PlannedSession,
  type PlannedSessionSpan,
  planTime,
  removePlannedSession,
} from '../queries/planned-sessions';
import { refreshOnTimeTrackingChanges } from '../queries/time-tracking-changes';
import type { TimeWriteResult } from '../queries/write-result';

const NO_VIEWER: TimeWriteResult = err({
  kind: 'failed',
  error: new Error('time is logged by a signed-in person'),
});

/** Where a session write started, recorded on its trace. */
export type PlannedSessionSurface =
  | 'calendar.drag'
  | 'calendar.popover'
  | 'calendar.sidebar'
  | 'calendar.keyboard'
  | 'task.time'
  | 'timer.undo';

async function traced(
  name: string,
  attributes: Record<string, string | number>,
  write: () => Promise<TimeWriteResult>
): Promise<TimeWriteResult> {
  const interaction = beginInteraction(name, { attributes });
  try {
    const result = await write();
    interaction.span.setAttr(
      'time.write.outcome',
      result.isOk() ? result.value.kind : result.error.kind
    );
    return result;
  } finally {
    interaction.end();
  }
}

/**
 * Plan, move, remove and log one's own sessions, wherever they show. Each
 * shows at once and waits offline in the durable queue, and each is one
 * interaction trace named for the write, with the task and session ids.
 */
export function createPlannedSessionWrites(
  capabilities: Pick<
    TimeTrackingCapabilities,
    'client' | 'cacheHost' | 'viewerId'
  >
) {
  const { client, cacheHost, viewerId } = capabilities;
  const dependencies = () => ({ client: client(), host: cacheHost() });
  return {
    plan(
      args: { taskId: string; startsAt: Date; endsAt: Date; id?: string },
      surface: PlannedSessionSurface
    ): Promise<TimeWriteResult> {
      return traced(
        'time.session.plan',
        {
          'task.id': args.taskId,
          'time.surface': surface,
          'time.session.minutes': Math.round(
            (args.endsAt.getTime() - args.startsAt.getTime()) / 60_000
          ),
        },
        () => planTime(args, dependencies())
      );
    },
    move(
      session: PlannedSession,
      startsAt: Date,
      endsAt: Date,
      surface: PlannedSessionSurface,
      attributes?: Record<string, string | number>
    ): Promise<TimeWriteResult> {
      return traced(
        'time.session.move',
        {
          'task.id': session.taskId,
          'time.session.id': session.id,
          'time.surface': surface,
          ...attributes,
        },
        () => movePlannedSession({ session, startsAt, endsAt }, dependencies())
      );
    },
    remove(
      session: PlannedSessionSpan,
      surface: PlannedSessionSurface
    ): Promise<TimeWriteResult> {
      return traced(
        'time.session.remove',
        {
          'task.id': session.taskId,
          'time.session.id': session.id,
          'time.surface': surface,
        },
        () => removePlannedSession({ session }, dependencies())
      );
    },
    log(
      session: PlannedSession,
      surface: PlannedSessionSurface
    ): Promise<TimeWriteResult> {
      const userId = viewerId();
      if (!userId) return Promise.resolve(NO_VIEWER);
      return traced(
        'time.session.log',
        {
          'task.id': session.taskId,
          'time.session.id': session.id,
          'time.surface': surface,
        },
        () =>
          logPlannedSession(
            {
              session,
              userId,
              timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
            },
            dependencies()
          )
      );
    },
  };
}

export type PlannedSessionWrites = ReturnType<
  typeof createPlannedSessionWrites
>;

/** A logged entry with the span that places it on a time grid. */
export type LoggedBlock = CoreLoggedBlock<LoggedTimeEntry, LoggedTimeTask>;

/**
 * The viewer's planned sessions and logged time over a range of days, for a
 * calendar page. The page reads the fixed windows covering it (at most two),
 * so neighbouring pages share one read and every write patches them in
 * place. Another session's change (a tab, the phone, an agent) and a
 * reconnect read them again.
 */
export function createPlannedSessionsInRange(
  range: Accessor<SessionWindow | undefined>
) {
  const { client } = useTimeTracking();
  const windows = createMemo(() => {
    const current = range();
    return current ? sessionWindows(current) : [];
  });
  const slots = [0, 1].map((index) =>
    createMemo(() => windows()[index], undefined, { equals: sameWindow })
  );
  const planned = slots.map((slot) => createPlannedSessionsQuery(slot, client));
  const logged = slots.map((slot) => createLoggedTimeQuery(slot, client));
  const active = <T>(reads: T[]) =>
    reads.filter((_, index) => slots[index]() !== undefined);

  const sessions = createMemo<PlannedSession[]>(() => {
    const current = range();
    if (!current) return [];
    return sessionsInRange(
      active(planned).map((read) => read.sessions()),
      current
    );
  });

  const loggedBlocks = createMemo<LoggedBlock[]>(() => {
    const current = range();
    if (!current) return [];
    return loggedBlocksInRange(
      active(logged).map((read) => ({
        entries: read.entries(),
        tasks: read.tasks(),
      })),
      current
    );
  });

  const refetchPlanned = () =>
    Promise.all(active(planned).map((read) => read.refetch()));
  const refetchLogged = () =>
    Promise.all(active(logged).map((read) => read.refetch()));
  refreshOnTimeTrackingChanges(
    async (change) => {
      const stale = readsStaleAfter(change);
      await Promise.all([
        stale.planned ? refetchPlanned() : undefined,
        stale.logged ? refetchLogged() : undefined,
      ]);
    },
    async () => {
      await Promise.all([refetchPlanned(), refetchLogged()]);
    }
  );

  return {
    /** Sessions overlapping the range, in no particular order. */
    sessions,
    /** Entries with a span overlapping the range; entries typed as a length alone are left out. */
    logged: loggedBlocks,
    /** A window has not answered yet. */
    pending: () =>
      active(planned).some((read) => read.pending()) ||
      active(logged).some((read) => read.pending()),
    /** Every read failed with nothing to show, as against a server without sessions. */
    failed: () => {
      const reads = [...active(planned), ...active(logged)];
      return reads.length > 0 && reads.every((read) => read.failed());
    },
    /** A window held more than one read returns. */
    incomplete: () =>
      active(planned).some((read) => !read.complete()) ||
      active(logged).some((read) => !read.complete()),
  };
}

export type PlannedSessionsInRange = ReturnType<
  typeof createPlannedSessionsInRange
>;

/** The viewer's sessions on one task, earliest first, kept current. */
export function createTaskPlannedSessions(
  taskId: Accessor<string | undefined>
) {
  const { client } = useTimeTracking();
  const read = createTaskPlannedSessionsQuery(taskId, client);
  refreshOnTimeTrackingChanges(
    async (change) => {
      if (change.plannedSessions && taskId()) await read.refetch();
    },
    async () => {
      if (taskId()) await read.refetch();
    }
  );
  return {
    sessions: read.sessions,
    nextCursor: read.nextCursor,
    pending: read.pending,
    failed: read.failed,
  };
}
