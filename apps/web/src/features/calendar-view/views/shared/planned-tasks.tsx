import {
  PLANNED_MARK_DAYS,
  plannedTaskIds,
} from '@app/features/calendar/core/calendar-session';
import { createBoundaryNow } from '@app/features/calendar/primitives/create-boundary-now';
import { createLocalToday } from '@app/features/calendar/primitives/create-local-today';
import { createPlannedSessionsInRange } from '@app/features/time-tracking/primitives/create-planned-sessions';
import { addDays, startOfDay } from 'date-fns';
import { createMemo, onCleanup } from 'solid-js';

/** Which of my tasks the Tasks list marks planned, and whether a row can be dropped on the grid. */
export interface PlannedTasksHandle {
  ids: () => readonly string[];
  isPlanned: (taskId: string) => boolean;
  canPlan: boolean;
}

/**
 * My planned sessions from today through the next four weeks, read from the
 * windows the calendar's pages share. A task is planned while one of them has
 * not ended. Renders nothing; hands the list its side through `onHandle`.
 */
export function PlannedTasks(props: {
  onHandle: (handle: PlannedTasksHandle | undefined) => void;
}) {
  const today = createLocalToday();
  const reads = createPlannedSessionsInRange(() => {
    const start = startOfDay(today());
    return { start, end: addDays(start, PLANNED_MARK_DAYS) };
  });
  const spans = createMemo(() =>
    reads.sessions().map((session) => ({
      taskId: session.taskId,
      end: new Date(session.endsAt),
    }))
  );
  const now = createBoundaryNow(() =>
    spans().map((span) => span.end.getTime())
  );
  const planned = createMemo(() => plannedTaskIds(spans(), now()));
  const ids = createMemo(() => [...planned()]);
  props.onHandle({
    ids,
    isPlanned: (taskId) => planned().has(taskId),
    get canPlan() {
      return !reads.failed();
    },
  });
  onCleanup(() => props.onHandle(undefined));
  return null;
}
