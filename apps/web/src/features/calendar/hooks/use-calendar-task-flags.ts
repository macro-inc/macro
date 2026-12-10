import { createDateBucketBoundariesSignal } from '@app/features/tasks-view/primitives/create-date-bucket-boundaries';
import { type Accessor, createMemo, untrack } from 'solid-js';
import type { CalendarGridTaskDues } from '../components/CalendarGrid';
import type { CalendarTaskRange } from '../core/calendar-task';
import {
  type CalendarTaskItem,
  calendarTaskUrgency,
} from '../utils/calendar-task-entity';
import {
  type CalendarTaskSurface,
  useCalendarTaskActions,
} from './use-calendar-task-actions';
import { useCalendarTaskDues } from './use-calendar-tasks';

/** What a task's row or chip on a calendar day does. */
export interface CalendarTaskRowActions {
  isOverdue: (task: CalendarTaskItem) => boolean;
  canComplete: (task: CalendarTaskItem) => boolean;
  complete: (task: CalendarTaskItem) => void;
  open: (task: CalendarTaskItem) => void;
}

export interface CalendarTaskFlags extends CalendarTaskRowActions {
  /** Tasks in the calendar's Tasks list due on the page's days, earliest first within a day. */
  tasks: Accessor<CalendarTaskItem[]>;
  /** Whether a window covering the page has yet to answer. */
  pending: Accessor<boolean>;
  /** Whether a window covering the page failed, so its flags are missing. */
  failed: Accessor<boolean>;
  /** The same flags as the grid takes them, by task id. */
  grid: CalendarGridTaskDues;
}

/**
 * The due flags a calendar page draws, and what pressing them does. Only
 * the page in view opens or completes a task.
 */
export function useCalendarTaskFlags(options: {
  range: Accessor<CalendarTaskRange | undefined>;
  surface: Accessor<CalendarTaskSurface>;
  isActive: Accessor<boolean>;
  extraTaskIds?: Accessor<readonly string[]>;
}): CalendarTaskFlags {
  const dues = useCalendarTaskDues(
    options.range,
    untrack(options.surface),
    options.extraTaskIds
  );
  const actions = useCalendarTaskActions();
  const calendar = createDateBucketBoundariesSignal();
  const byId = createMemo(
    () => new Map(dues.tasks().map((task) => [task.id, task]))
  );
  const isOverdue = (task: CalendarTaskItem) =>
    calendarTaskUrgency(task, calendar(), Date.now()) === 'danger';
  const complete = (task: CalendarTaskItem) => {
    if (options.isActive()) actions.complete(task, options.surface());
  };
  const open = (task: CalendarTaskItem) => {
    if (options.isActive()) actions.open(task, options.surface());
  };
  const withTask =
    <T>(fallback: T, use: (task: CalendarTaskItem) => T) =>
    (taskId: string) => {
      const task = byId().get(taskId);
      return task ? use(task) : fallback;
    };
  return {
    tasks: dues.tasks,
    pending: dues.pending,
    failed: dues.failed,
    isOverdue,
    canComplete: actions.canComplete,
    complete,
    open,
    grid: {
      get tasks() {
        return dues.tasks();
      },
      isOverdue: withTask(false, isOverdue),
      canComplete: withTask(false, actions.canComplete),
      complete: withTask(undefined, complete),
      open: withTask(undefined, open),
    },
  };
}
