import { useCalendarView } from '@app/features/calendar/components/CalendarViewContext';
import {
  blockDropsOnTaskClose,
  type CalendarSessionBlock,
  nextPlannedSessionByTask,
  PLANNED_MARK_DAYS,
  plannedTaskIds,
  sessionBoundaries,
} from '@app/features/calendar/core/calendar-session';
import {
  type SessionEditField,
  type SessionTimeSpan,
  sameSessionSpan,
} from '@app/features/calendar/core/session-edit';
import { useCalendarTaskActions } from '@app/features/calendar/hooks/use-calendar-task-actions';
import { createBoundaryNow } from '@app/features/calendar/primitives/create-boundary-now';
import { createLocalToday } from '@app/features/calendar/primitives/create-local-today';
import {
  type CalendarTaskItem,
  calendarTaskOf,
} from '@app/features/calendar/utils/calendar-task-entity';
import { formatEventScheduleInEnglish } from '@app/features/calendar/utils/event-schedule';
import { useTimeTracking } from '@app/features/time-tracking/context/time-tracking-context';
import { formatLength } from '@app/features/time-tracking/core/format-length';
import {
  createPlannedSessionsInRange,
  createPlannedSessionWrites,
} from '@app/features/time-tracking/primitives/create-planned-sessions';
import {
  type PlannedSession,
  sessionTaskEntity,
} from '@app/features/time-tracking/queries/planned-sessions';
import { createTimerActions } from '@app/features/time-tracking/views/shared/timer-actions';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { addDays, differenceInMinutes, startOfDay } from 'date-fns';
import {
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  Show,
  untrack,
} from 'solid-js';
import { SessionDetailsOverlay } from '../../session-details';

/** Which of my tasks the Tasks list marks planned, and whether a row can be dropped or edited. */
export interface PlannedTasksHandle {
  ids: () => readonly string[];
  isPlanned: (taskId: string) => boolean;
  nextSession: (taskId: string) => PlannedSession | undefined;
  editSession: (task: CalendarTaskItem, anchor: HTMLElement) => void;
  canPlan: boolean;
}

/**
 * My planned sessions from today through the next four weeks, read from the
 * windows the calendar's pages share. A task is planned while one of them has
 * not ended. Also owns the inline time editor opened from a sidebar row's
 * planned mark or keyboard shortcut.
 */
export function PlannedTasks(props: {
  onHandle: (handle: PlannedTasksHandle | undefined) => void;
}) {
  const today = createLocalToday();
  const capabilities = useTimeTracking();
  const timer = capabilities.runningTimer;
  const writes = createPlannedSessionWrites(capabilities);
  const timerActions = createTimerActions(capabilities);
  const taskActions = useCalendarTaskActions();
  const calendarView = useCalendarView();

  const windowRange = createMemo(() => {
    const start = startOfDay(today());
    return { start, end: addDays(start, PLANNED_MARK_DAYS) };
  });
  const reads = createPlannedSessionsInRange(windowRange);
  const allSpans = createMemo(() =>
    reads.sessions().map((session) => ({
      taskId: session.taskId,
      start: new Date(session.startsAt),
      end: new Date(session.endsAt),
    }))
  );
  const now = createBoundaryNow(() => sessionBoundaries(allSpans()));
  const activeSessions = createMemo(() => {
    const currentNow = now();
    return reads.sessions().filter((session) => {
      const entity = sessionTaskEntity(session.task);
      const task = entity ? calendarTaskOf(entity) : undefined;
      if (
        task &&
        (task.completed || task.canceled) &&
        blockDropsOnTaskClose({ start: new Date(session.startsAt) }, currentNow)
      ) {
        return false;
      }
      return true;
    });
  });
  const sessionsById = createMemo(
    () => new Map(activeSessions().map((session) => [session.id, session]))
  );
  const spans = createMemo(() =>
    activeSessions().map((session) => ({
      taskId: session.taskId,
      end: new Date(session.endsAt),
    }))
  );
  const planned = createMemo(() => plannedTaskIds(spans(), now()));
  const nextByTask = createMemo(() =>
    nextPlannedSessionByTask(activeSessions(), now())
  );
  const ids = createMemo(() => [...planned()]);

  const [selected, setSelected] = createSignal<{
    sessionId: string | undefined;
    session: PlannedSession;
    task: CalendarTaskItem;
    anchor: HTMLElement;
  }>();
  const [pendingEdit, setPendingEdit] = createSignal<{
    sessionId: string;
    start: Date;
    end: Date;
    seq: number;
  }>();
  let editSeq = 0;

  const closeDetails = () =>
    setSelected((current) => current && { ...current, sessionId: undefined });

  const editSession = (task: CalendarTaskItem, anchor: HTMLElement) => {
    const session = nextByTask().get(task.id);
    if (!session) return;
    calendarView.closeEventDetails();
    setSelected({ sessionId: session.id, session, task, anchor });
  };

  props.onHandle({
    ids,
    isPlanned: (taskId) => planned().has(taskId),
    nextSession: (taskId) => nextByTask().get(taskId),
    editSession,
    get canPlan() {
      return !reads.failed();
    },
  });
  onCleanup(() => props.onHandle(undefined));

  const selectedSession = createMemo(() => {
    const current = selected();
    if (!current?.sessionId) return undefined;
    const live = sessionsById().get(current.sessionId);
    if (live) return live;
    if (reads.pending()) return current.session;
    const range = windowRange();
    const start = new Date(current.session.startsAt);
    const end = new Date(current.session.endsAt);
    if (start >= range.end || end <= range.start) return current.session;
    return undefined;
  });

  const selectedBlock = createMemo(
    (): CalendarSessionBlock<CalendarTaskItem> | undefined => {
      const current = selected();
      const session = selectedSession();
      if (!current?.sessionId || !session) return undefined;
      const pending = pendingEdit();
      const usePending = pending?.sessionId === session.id;
      const start = usePending ? pending.start : new Date(session.startsAt);
      const end = usePending ? pending.end : new Date(session.endsAt);
      const entity = sessionTaskEntity(session.task);
      const task = entity ? calendarTaskOf(entity) : current.task;
      const closed = task.completed || task.canceled;
      return {
        id: session.id,
        blockId: `task-session:${session.id}`,
        taskId: session.taskId,
        start,
        end,
        task,
        kind: end <= now() ? 'missed' : 'planned',
        movable: !closed,
      };
    }
  );

  const editTime = (
    session: PlannedSession,
    next: SessionTimeSpan,
    field: SessionEditField
  ) => {
    const current = selectedBlock();
    const currentSpan = current
      ? { start: current.start, end: current.end }
      : { start: new Date(session.startsAt), end: new Date(session.endsAt) };
    if (sameSessionSpan(currentSpan, next)) return;
    const seq = ++editSeq;
    setPendingEdit({
      sessionId: session.id,
      start: next.start,
      end: next.end,
      seq,
    });
    const save = async () => {
      const result = await writes.move(
        session,
        next.start,
        next.end,
        'calendar.sidebar',
        { 'calendar.session.edit.field': field }
      );
      if (result.isErr()) {
        toast.failure(t('calendar.sessionSaveFailed'));
      } else if (editSeq === seq) {
        setSelected((existing) =>
          existing?.sessionId === session.id
            ? {
                ...existing,
                session: {
                  ...session,
                  startsAt: next.start.toISOString(),
                  endsAt: next.end.toISOString(),
                  minutes: Math.max(
                    1,
                    differenceInMinutes(next.end, next.start)
                  ),
                },
              }
            : existing
        );
      }
      if (editSeq === seq) setPendingEdit(undefined);
    };
    fireAndForget(save(), 'calendar.sidebar.session.edit');
  };

  const report = async (write: ReturnType<typeof writes.remove>) => {
    const result = await write;
    if (result.isErr()) toast.failure(t('calendar.sessionSaveFailed'));
  };

  const remove = (session: PlannedSession) => {
    closeDetails();
    fireAndForget(
      report(writes.remove(session, 'calendar.sidebar')),
      'calendar.sidebar.session.remove'
    );
  };

  const log = (session: PlannedSession) => {
    closeDetails();
    fireAndForget(
      report(writes.log(session, 'calendar.sidebar')),
      'calendar.sidebar.session.log'
    );
  };

  createEffect(() => {
    const sessionId = selected()?.sessionId;
    if (sessionId && !reads.pending() && !selectedBlock()) {
      closeDetails();
    }
  });

  return (
    <Show when={selected()?.sessionId} keyed>
      {(_sessionId) => (
        <Show when={selectedBlock()}>
          {(initialBlock) => {
            const block = createMemo(
              (last: CalendarSessionBlock<CalendarTaskItem>) =>
                selectedBlock() ?? last,
              untrack(initialBlock)
            );
            const session = () => selectedSession();
            const timesTask = () => timer.timer()?.taskId === block().taskId;
            return (
              <SessionDetailsOverlay
                anchor={() => selected()?.anchor}
                title={block().task?.title || t('calendar.untitledTask')}
                outsidePress="menu"
                onClose={closeDetails}
                block={block()}
                when={formatEventScheduleInEnglish(
                  {
                    start: block().start.toISOString(),
                    end: block().end.toISOString(),
                    allDay: false,
                  },
                  calendarView.displaySettings.timeFormat
                )}
                timeFormat={calendarView.displaySettings.timeFormat}
                weekStartsOn={calendarView.displaySettings.weekStartsOn}
                timerSeconds={timesTask() ? timer.seconds() : undefined}
                timerDisabled={timer.busy() || timer.offline()}
                startDisabled={
                  timer.busy() || timer.offline() || timer.pending()
                }
                logLabel={
                  block().kind === 'missed'
                    ? t('calendar.logSession', {
                        length: formatLength(
                          differenceInMinutes(block().end, block().start)
                        ),
                      })
                    : undefined
                }
                canComplete={
                  block().task ? taskActions.canComplete(block().task!) : false
                }
                onComplete={() => {
                  const current = block();
                  const task = current.task;
                  if (!task) return;
                  if (blockDropsOnTaskClose(current, now())) closeDetails();
                  taskActions.complete(task, 'sidebar');
                }}
                onOpenTask={() => {
                  const task = block().task;
                  if (!task) return;
                  closeDetails();
                  taskActions.open(task, 'sidebar');
                }}
                onChangeTime={(next, field) => {
                  const current = session();
                  if (current) editTime(current, next, field);
                }}
                onStartTimer={() => {
                  const current = session();
                  fireAndForget(
                    timerActions.start(block().taskId, current?.id),
                    'calendar.sidebar.timer'
                  );
                }}
                onStopTimer={() =>
                  fireAndForget(timerActions.stop(), 'calendar.sidebar.timer')
                }
                onLog={() => {
                  const current = session();
                  if (current) log(current);
                }}
                onRemove={() => {
                  const current = session();
                  if (current) remove(current);
                }}
              />
            );
          }}
        </Show>
      )}
    </Show>
  );
}
