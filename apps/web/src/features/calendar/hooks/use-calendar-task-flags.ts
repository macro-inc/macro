import { createDateBucketBoundariesSignal } from '@app/features/tasks-view/primitives/create-date-bucket-boundaries';
import { beginInteraction } from '@app/observability/flow';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  untrack,
} from 'solid-js';
import type { CalendarGridTaskDues } from '../components/CalendarGrid';
import type { CalendarTaskRange } from '../core/calendar-task';
import { sessionLocalDate } from '../core/session-edit';
import {
  type CalendarTaskItem,
  calendarTaskUrgency,
} from '../utils/calendar-task-entity';
import {
  type CalendarTaskSurface,
  useCalendarTaskActions,
} from './use-calendar-task-actions';
import { useCalendarTaskDues } from './use-calendar-tasks';
import { useCalendarTasksFlag } from './use-calendar-ui-flag';

/** What a task's row or chip on a calendar day does. */
export interface CalendarTaskRowActions {
  isOverdue: (task: CalendarTaskItem) => boolean;
  canComplete: (task: CalendarTaskItem) => boolean;
  complete: (task: CalendarTaskItem) => void;
  open: (task: CalendarTaskItem, anchor?: HTMLElement) => void;
}

export interface CalendarTaskSelection {
  task: CalendarTaskItem;
  anchor: HTMLElement | undefined;
  returnFocus?: HTMLElement;
}

export interface CalendarTaskFlags extends CalendarTaskRowActions {
  selected: Accessor<CalendarTaskSelection | undefined>;
  selectedTask: Accessor<CalendarTaskItem | undefined>;
  close: () => void;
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
  onOpen?: () => void;
}): CalendarTaskFlags {
  const dues = useCalendarTaskDues(
    options.range,
    untrack(options.surface),
    options.extraTaskIds
  );
  const actions = useCalendarTaskActions();
  const [selected, setSelected] = createSignal<CalendarTaskSelection>();
  const enabled = useCalendarTasksFlag();
  createEffect(() => {
    if (!enabled()) setSelected(undefined);
  });
  const calendar = createDateBucketBoundariesSignal();
  const byId = createMemo(
    () => new Map(dues.tasks().map((task) => [task.id, task]))
  );
  const isOverdue = (task: CalendarTaskItem) =>
    calendarTaskUrgency(task, calendar(), Date.now()) === 'danger';
  const complete = (task: CalendarTaskItem) => {
    if (options.isActive()) actions.complete(task, options.surface());
  };
  const open = (task: CalendarTaskItem, anchor?: HTMLElement) => {
    if (!options.isActive()) return;
    const interaction = beginInteraction('calendar.task.details', {
      attributes: {
        'calendar.tasks.surface': options.surface(),
        'entity.id': task.id,
      },
    });
    options.onOpen?.();
    const day = task.due ? sessionLocalDate(task.due) : undefined;
    const opener =
      anchor ??
      (document.activeElement instanceof HTMLElement
        ? document.activeElement
        : undefined);
    const grid = opener?.closest('.fc');
    // A flag that leaves the page hands focus to its day: the grid's day cell,
    // or the Agenda day section the row sat in.
    const returnFocus = day
      ? (grid?.querySelector<HTMLElement>(`.fc-day[data-date="${day}"]`) ??
        opener?.closest<HTMLElement>('[data-agenda-day]') ??
        undefined)
      : undefined;
    setSelected({ task, returnFocus, anchor: opener });
    interaction.end();
  };
  const selectedTask = createMemo(() => {
    const current = selected();
    return current ? (byId().get(current.task.id) ?? current.task) : undefined;
  });
  const withTask =
    <T>(fallback: T, use: (task: CalendarTaskItem) => T) =>
    (taskId: string) => {
      const task = byId().get(taskId);
      return task ? use(task) : fallback;
    };
  return {
    selected,
    selectedTask,
    close: () => setSelected(undefined),
    tasks: dues.tasks,
    pending: dues.pending,
    failed: dues.failed,
    isOverdue,
    canComplete: actions.canComplete,
    complete,
    open,
    grid: {
      mounted: (taskId, anchor) => {
        setSelected((current) =>
          current?.task.id === taskId ? { ...current, anchor } : current
        );
      },
      get tasks() {
        return dues.tasks();
      },
      isOverdue: withTask(false, isOverdue),
      canComplete: withTask(false, actions.canComplete),
      complete: withTask(undefined, complete),
      open: (taskId, anchor) => {
        const task = byId().get(taskId);
        if (task) open(task, anchor);
      },
    },
  };
}
