import { addMinutes } from 'date-fns';
import type { CalendarTask } from './calendar-task';

/** The Tasks list marks a task planned within this many days from today. */
export const PLANNED_MARK_DAYS = 28;

/** How long a task dropped on a slot is planned for. */
export const DROPPED_SESSION_MINUTES = 60;

const PLANNED_PREFIX = 'task-session:';
const LOGGED_PREFIX = 'task-logged:';

/**
 * A block of a task's time: planned ahead, planned and passed without being
 * logged (missed), or logged.
 */
export type CalendarSessionKind = 'planned' | 'missed' | 'logged';

/** A planned session or a logged entry, with the span it covers and its task. */
export interface CalendarSessionSpan<T> {
  /** The session's or the entry's own id. */
  id: string;
  taskId: string;
  start: Date;
  end: Date;
  /** Undefined when the task could not be read. */
  task: T | undefined;
}

/** One block on the calendar, rendered under an id no occurrence has. */
export interface CalendarSessionBlock<T extends CalendarTask = CalendarTask>
  extends CalendarSessionSpan<T> {
  blockId: string;
  kind: CalendarSessionKind;
  /**
   * Whether a drag can move or resize it: planned time of an open task. A
   * closed task's time stays put, as logged time does, so a move can never
   * carry it ahead, where it would go.
   */
  movable: boolean;
}

/** The session or entry a rendered id stands for, or none for every other chip. */
export function sessionOfBlockId(
  blockId: string
): { kind: 'planned' | 'logged'; id: string } | undefined {
  if (blockId.startsWith(PLANNED_PREFIX)) {
    return { kind: 'planned', id: blockId.slice(PLANNED_PREFIX.length) };
  }
  if (blockId.startsWith(LOGGED_PREFIX)) {
    return { kind: 'logged', id: blockId.slice(LOGGED_PREFIX.length) };
  }
  return undefined;
}

export function isSessionBlockId(blockId: string): boolean {
  return sessionOfBlockId(blockId) !== undefined;
}

const isClosed = (task: { completed: boolean; canceled: boolean }) =>
  task.completed || task.canceled;

/**
 * The blocks a page draws. A planned session that ended is missed. Once its
 * task is closed, a session that has not started goes, as the server
 * releases it; one that started stays, as logged time does.
 */
export function calendarSessionBlocks<
  T extends CalendarTask & { canceled: boolean },
>(
  planned: readonly CalendarSessionSpan<T>[],
  logged: readonly CalendarSessionSpan<T>[],
  now: Date
): CalendarSessionBlock<T>[] {
  return [
    ...planned.flatMap((session): CalendarSessionBlock<T>[] => {
      if (session.task && isClosed(session.task) && session.start > now) {
        return [];
      }
      return [
        {
          ...session,
          blockId: `${PLANNED_PREFIX}${session.id}`,
          kind: session.end <= now ? 'missed' : 'planned',
          movable: !(session.task && isClosed(session.task)),
        },
      ];
    }),
    ...logged.map(
      (entry): CalendarSessionBlock<T> => ({
        ...entry,
        blockId: `${LOGGED_PREFIX}${entry.id}`,
        kind: 'logged',
        movable: false,
      })
    ),
  ];
}

/**
 * The instants at which a page's blocks change kind: a session starting
 * (a closed task's session leaves) and ending (it is missed). The page reads
 * the time again only then.
 */
export function sessionBoundaries(
  planned: readonly Pick<CalendarSessionSpan<unknown>, 'start' | 'end'>[]
): number[] {
  return planned.flatMap((session) => [
    session.start.getTime(),
    session.end.getTime(),
  ]);
}

/** Tasks with a planned session that has not ended: the Tasks list marks them. */
export function plannedTaskIds(
  planned: readonly Pick<CalendarSessionSpan<unknown>, 'taskId' | 'end'>[],
  now: Date
): Set<string> {
  return new Set(
    planned
      .filter((session) => session.end > now)
      .map((session) => session.taskId)
  );
}

/** The span a task dropped on a slot is planned for. */
export function droppedSessionSpan(start: Date): { start: Date; end: Date } {
  return { start, end: addMinutes(start, DROPPED_SESSION_MINUTES) };
}

/** Whether a block spans this instant: a timer on its task is running in it. */
export function blockSpans(
  block: Pick<CalendarSessionSpan<unknown>, 'start' | 'end'>,
  now: number
): boolean {
  return block.start.getTime() <= now && now < block.end.getTime();
}

/** Where a task dragged from the Tasks list keeps its id on the preview block. */
export const TASK_DRAG_PROP = 'calendarTaskDrag';

const KIND_CLASSES: Record<CalendarSessionKind | 'preview', string[]> = {
  planned: ['calendar-task-session', 'calendar-task-session-planned'],
  missed: ['calendar-task-session', 'calendar-task-session-missed'],
  logged: ['calendar-task-session', 'calendar-task-session-logged'],
  preview: ['calendar-task-session', 'calendar-task-session-planned'],
};

export function sessionClassNames(
  kind: CalendarSessionKind | 'preview'
): string[] {
  return KIND_CLASSES[kind];
}

/**
 * The block a task dragged from the Tasks list shows over the grid: a planned
 * hour. The drop plans it; the calendar never adds the preview itself.
 */
export function taskDragEventData(task: { id: string; title: string }) {
  return {
    title: task.title,
    duration: { minutes: DROPPED_SESSION_MINUTES },
    create: false,
    classNames: sessionClassNames('preview'),
    extendedProps: { [TASK_DRAG_PROP]: task.id },
  };
}

/** The task a preview block is dragging, or none for every other chip. */
export function draggedTaskOf(extendedProps: Record<string, unknown>) {
  const taskId = extendedProps[TASK_DRAG_PROP];
  return typeof taskId === 'string' ? taskId : undefined;
}

/**
 * A block as the lists that lay events out by day (Agenda) take it: timed,
 * where an event of the same span would sit.
 */
export interface CalendarSessionDayItem<T extends CalendarTask = CalendarTask> {
  id: string;
  start: string;
  end: string;
  allDay: false;
  isCancelled: false;
  title: string;
  block: CalendarSessionBlock<T>;
}

export function sessionDayItem<T extends CalendarTask>(
  block: CalendarSessionBlock<T>
): CalendarSessionDayItem<T> {
  return {
    id: block.blockId,
    start: block.start.toISOString(),
    end: block.end.toISOString(),
    allDay: false,
    isCancelled: false,
    title: block.task?.title ?? '',
    block,
  };
}

export function isSessionDayItem<T extends CalendarTask>(
  item: object
): item is CalendarSessionDayItem<T> {
  return 'block' in item;
}
