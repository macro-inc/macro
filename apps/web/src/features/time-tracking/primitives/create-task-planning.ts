import { err } from 'neverthrow';
import { type Accessor, createMemo } from 'solid-js';
import { useTimeTracking } from '../context/time-tracking-context';
import type { PlannedSession } from '../queries/planned-sessions';
import type { TimeWriteResult } from '../queries/write-result';
import { createNextPlanned } from './create-next-planned';
import {
  createPlannedSessionWrites,
  createTaskPlannedSessions,
} from './create-planned-sessions';

const NO_TASK: TimeWriteResult = err({
  kind: 'failed',
  error: new Error('time is planned on a task'),
});

/**
 * The viewer's planned sessions on a task, for its Time pill and panel: the
 * sessions, the next one, and the writes on them. Nothing is read while
 * `taskId` is unset, and a read the server cannot answer lists nothing, so
 * the pill and panel look as they do without plans.
 */
export function createTaskPlanning(taskId: Accessor<string | undefined>) {
  const read = createTaskPlannedSessions(taskId);
  const writes = createPlannedSessionWrites(useTimeTracking());
  const sessions = (): readonly PlannedSession[] =>
    read.failed() ? [] : read.sessions();
  const nextSession = createNextPlanned(sessions);
  const next = createMemo(() => {
    const session = nextSession();
    return session ? new Date(session.startsAt) : undefined;
  });
  return {
    sessions,
    next,
    plan: (span: { start: Date; end: Date }): Promise<TimeWriteResult> => {
      const id = taskId();
      if (!id) return Promise.resolve(NO_TASK);
      return writes.plan(
        { taskId: id, startsAt: span.start, endsAt: span.end },
        'task.time'
      );
    },
    remove: (session: PlannedSession) => writes.remove(session, 'task.time'),
    log: (session: PlannedSession) => writes.log(session, 'task.time'),
  };
}

export type TaskPlanning = ReturnType<typeof createTaskPlanning>;
