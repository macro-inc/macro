import {
  type DateField,
  type PickedDates,
  pickDay,
  pickMoment,
  type StartDue,
} from '@property/utils/start-due';
import { addDays, addMinutes, startOfDay } from 'date-fns';
import { droppedSessionSpan, sessionClassNames } from './calendar-session';
import { TIMED_DUE_MARKER_MINUTES } from './calendar-task';

/** What a task dropped on a time sets: an hour of planned time, or its due date. */
export type TaskDropChoice = 'plan' | 'due';

/**
 * A task dropped on a time, waiting for a choice: the grid draws it where the
 * choice would put it, an hour block for planned time or the due pin at the
 * dropped time for the due date. While its plan is out, the planned block
 * being saved stands in for it.
 */
export interface CalendarTaskDropPreview {
  taskId: string;
  title: string;
  start: Date;
  choice: TaskDropChoice;
  saving: boolean;
}

/** A task from the Tasks list dropped on the grid. */
export interface CalendarTaskDrop {
  taskId: string;
  date: Date;
  /** Dropped on a day (the all-day row, or Month) rather than a time. */
  allDay: boolean;
}

/** The block a waiting drop holds its slot with, which its choices sit beside. */
export const TASK_DROP_SLOT_ID = 'task-drop:slot';
/** The due pin a waiting drop shows at its time while Due date is chosen. */
export const TASK_DROP_DUE_ID = 'task-drop:due';

export function isTaskDropPreviewId(id: string): boolean {
  return id === TASK_DROP_SLOT_ID || id === TASK_DROP_DUE_ID;
}

/**
 * The previews a waiting drop draws. The slot is held while it is not drawn,
 * behind the grid where it moves no event aside, so the choices stay beside
 * the time it was dropped on.
 */
export function taskDropPreviewEvents(preview: CalendarTaskDropPreview) {
  const span = droppedSessionSpan(preview.start);
  const drawn = preview.choice === 'plan' && !preview.saving;
  const slot = {
    id: TASK_DROP_SLOT_ID,
    title: preview.title,
    start: span.start,
    end: span.end,
    allDay: false,
    editable: false,
    startEditable: false,
    durationEditable: false,
    ...(drawn
      ? // Drawn as the drag preview it replaces, which is FullCalendar's mirror.
        { classNames: [...sessionClassNames('preview'), 'fc-event-mirror'] }
      : {
          display: 'background' as const,
          classNames: ['calendar-task-drop-slot-held'],
        }),
  };
  if (preview.choice === 'plan') return [slot];
  return [
    slot,
    {
      id: TASK_DROP_DUE_ID,
      title: preview.title,
      start: preview.start,
      end: new Date(
        Math.min(
          addMinutes(preview.start, TIMED_DUE_MARKER_MINUTES).getTime(),
          startOfDay(addDays(preview.start, 1)).getTime()
        )
      ),
      allDay: false,
      editable: false,
      startEditable: false,
      durationEditable: false,
      classNames: [
        'calendar-task-due',
        'calendar-task-due-timed',
        'calendar-task-drop-due',
      ],
    },
  ];
}

/**
 * A task's dates once a drop sets its due date, by the date picker's rules: a
 * time keeps its time of day (`pickMoment`) and a day is a whole day
 * (`pickDay`), the start following as the picker moves it. `changed` is the
 * order to save them in, as the picker saves: a due date before a start that
 * moves past the one saved.
 */
export function droppedDueDates(
  dates: StartDue,
  at: Date,
  allDay: boolean
): PickedDates {
  const picked = allDay
    ? pickDay(dates, 'due', startOfDay(at))
    : pickMoment(dates, 'due', at);
  const { start } = picked.dates;
  const dueFirst =
    picked.changed.includes('due') &&
    start !== null &&
    dates.due !== null &&
    start > dates.due;
  const changed: DateField[] = dueFirst
    ? ['due', ...picked.changed.filter((end) => end !== 'due')]
    : picked.changed;
  return { dates: picked.dates, changed };
}

/**
 * Orders each task's drop reads and writes, including across calendar mounts.
 * Failures release the next operation without hiding the caller's error.
 */
export function createTaskDropQueue() {
  const pending = new Map<string, Promise<void>>();
  return async function run<T>(
    key: string,
    operation: () => Promise<T>
  ): Promise<T> {
    const previous = pending.get(key);
    let release!: () => void;
    const settled = new Promise<void>((resolve) => {
      release = resolve;
    });
    pending.set(key, settled);
    try {
      if (previous) await previous;
      return await operation();
    } finally {
      release();
      if (pending.get(key) === settled) pending.delete(key);
    }
  };
}
