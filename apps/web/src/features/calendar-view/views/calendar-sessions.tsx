import type {
  CalendarGridSessionChange,
  CalendarGridTaskSessions,
} from '@app/features/calendar/components/CalendarGrid';
import { useCalendarView } from '@app/features/calendar/components/CalendarViewContext';
import {
  blockDropsOnTaskClose,
  blockShowsRunningTimer,
  type CalendarSessionBlock,
  type CalendarSessionSpan,
  calendarSessionBlocks,
  sessionBoundaries,
  sessionOfBlockId,
} from '@app/features/calendar/core/calendar-session';
import {
  type SessionEditField,
  type SessionTimeSpan,
  sameSessionSpan,
} from '@app/features/calendar/core/session-edit';
import {
  type CalendarTaskSurface,
  useCalendarTaskActions,
} from '@app/features/calendar/hooks/use-calendar-task-actions';
import { createBoundaryNow } from '@app/features/calendar/primitives/create-boundary-now';
import type { CalendarTimeFormat } from '@app/features/calendar/types';
import {
  type CalendarTaskItem,
  calendarTaskOf,
} from '@app/features/calendar/utils/calendar-task-entity';
import { formatEventScheduleInEnglish } from '@app/features/calendar/utils/event-schedule';
import { useTimeTracking } from '@app/features/time-tracking/context/time-tracking-context';
import { formatLength } from '@app/features/time-tracking/core/format-length';
import type { SessionWindow } from '@app/features/time-tracking/core/session-windows';
import {
  createPlannedSessionsInRange,
  createPlannedSessionWrites,
} from '@app/features/time-tracking/primitives/create-planned-sessions';
import {
  type LoggedTimeTask,
  type PlannedSessionTask,
  sessionTaskEntity,
} from '@app/features/time-tracking/queries/planned-sessions';
import type { TimeWriteResult } from '@app/features/time-tracking/queries/write-result';
import { createTimerActions } from '@app/features/time-tracking/views/shared/timer-actions';
import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { differenceInMinutes } from 'date-fns';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  Show,
  untrack,
} from 'solid-js';
import { SessionDetailsOverlay } from '../session-details';

type TaskBlock = CalendarSessionBlock<CalendarTaskItem>;

/** What a calendar page or Agenda window takes from its sessions: the blocks and what they do, and closing their details. */
export interface CalendarSessionsHandle {
  binding: CalendarGridTaskSessions;
  closeDetails: () => void;
}

function taskOf(
  task: PlannedSessionTask | LoggedTimeTask | null | undefined
): CalendarTaskItem | undefined {
  const entity = sessionTaskEntity(task);
  return entity ? calendarTaskOf(entity) : undefined;
}

async function report(
  write: Promise<TimeWriteResult>,
  onFailure?: () => void
): Promise<void> {
  const result = await write;
  if (result.isOk()) return;
  onFailure?.();
  toast.failure(t('calendar.sessionSaveFailed'));
}

/**
 * The planned and logged time of a calendar page or Agenda window: the
 * blocks it draws, what dragging, ticking and pressing them does, and the
 * details a block opens. Only a page in view changes anything. It renders
 * nothing but those details, and hands its host the rest through `onHandle`.
 */
export function CalendarSessions(props: {
  range: Accessor<SessionWindow | undefined>;
  isActive: Accessor<boolean>;
  surface: CalendarTaskSurface;
  timeFormat: Accessor<CalendarTimeFormat>;
  /**
   * Whether a pressed block opens its details. A host can take the press
   * instead, as a page does to close a new event's draft first.
   */
  canSelect?: () => boolean;
  onHandle: (handle: CalendarSessionsHandle | undefined) => void;
}) {
  const capabilities = useTimeTracking();
  const timer = capabilities.runningTimer;
  const reads = createPlannedSessionsInRange(props.range);
  usePending(
    'calendar.sessions.load',
    () => props.range() !== undefined && reads.pending(),
    { 'calendar.tasks.surface': props.surface }
  );
  const writes = createPlannedSessionWrites(capabilities);
  const timerActions = createTimerActions(capabilities);
  const taskActions = useCalendarTaskActions();
  const calendarView = useCalendarView();

  const sessionsById = createMemo(
    () => new Map(reads.sessions().map((session) => [session.id, session]))
  );
  const planned = createMemo(() =>
    reads.sessions().map(
      (session): CalendarSessionSpan<CalendarTaskItem> => ({
        id: session.id,
        taskId: session.taskId,
        start: new Date(session.startsAt),
        end: new Date(session.endsAt),
        task: taskOf(session.task),
      })
    )
  );
  const logged = createMemo(() =>
    reads.logged().map(
      (block): CalendarSessionSpan<CalendarTaskItem> => ({
        id: block.entry.id,
        taskId: block.entry.taskId,
        start: block.start,
        end: block.end,
        task: taskOf(block.task),
      })
    )
  );
  const now = createBoundaryNow(() => sessionBoundaries(planned()));
  const blocks = createMemo(() =>
    calendarSessionBlocks(planned(), logged(), now())
  );
  const blocksById = createMemo(
    () => new Map(blocks().map((block) => [block.blockId, block]))
  );
  const sessionOf = (blockId: string) => {
    const source = sessionOfBlockId(blockId);
    return source?.kind === 'planned'
      ? sessionsById().get(source.id)
      : undefined;
  };
  const run = (write: Promise<TimeWriteResult>, onFailure?: () => void) =>
    fireAndForget(report(write, onFailure), 'calendar.sessions');

  // The anchor outlives the details, so closing them can hand focus back.
  const [selected, setSelected] = createSignal<{
    blockId: string | undefined;
    anchor: HTMLElement;
  }>();
  const selectedBlockId = () =>
    props.isActive() ? selected()?.blockId : undefined;
  const closeDetails = () =>
    setSelected((current) => current && { ...current, blockId: undefined });
  createEffect(
    on(
      props.isActive,
      (active) => {
        if (!active) closeDetails();
      },
      { defer: true }
    )
  );
  /** Whether the running timer is on this block's task. */
  const timesTask = (block: TaskBlock) =>
    block.kind !== 'logged' && timer.timer()?.taskId === block.taskId;

  const change = (blockId: string, next: CalendarGridSessionChange) => {
    const session = sessionOf(blockId);
    if (!session || !props.isActive()) {
      next.revert();
      return;
    }
    if (next.copy) {
      run(
        writes.plan(
          { taskId: session.taskId, startsAt: next.start, endsAt: next.end },
          'calendar.drag'
        )
      );
      return;
    }
    run(
      writes.move(session, next.start, next.end, 'calendar.drag'),
      next.revert
    );
  };

  const binding: CalendarGridTaskSessions = {
    get blocks() {
      return blocks();
    },
    get selectedBlockId() {
      return selectedBlockId();
    },
    get canPlan() {
      return !reads.failed();
    },
    canComplete: (blockId) => {
      const task = blocksById().get(blockId)?.task;
      return task ? taskActions.canComplete(task) : false;
    },
    complete: (blockId) => {
      const block = blocksById().get(blockId);
      if (!block?.task || !props.isActive()) return;
      const open = selectedBlock();
      if (
        open &&
        open.taskId === block.taskId &&
        blockDropsOnTaskClose(open, now())
      ) {
        closeDetails();
      }
      taskActions.complete(block.task, props.surface);
    },
    timerSeconds: (blockId) => {
      const block = blocksById().get(blockId);
      const running = timer.timer();
      if (
        !block ||
        block.kind === 'logged' ||
        !running ||
        running.taskId !== block.taskId
      ) {
        return undefined;
      }
      const nowMs = running.plannedSessionId ? 0 : timer.now();
      return blockShowsRunningTimer(block, running, nowMs)
        ? timer.seconds()
        : undefined;
    },
    select: (blockId, element) => {
      if (!props.isActive() || props.canSelect?.() === false) return;
      calendarView.closeEventDetails();
      setSelected({ blockId, anchor: element });
    },
    mounted: (blockId, element) => {
      if (selected()?.blockId === blockId) {
        setSelected({ blockId, anchor: element });
      }
    },
    change,
  };
  props.onHandle({ binding, closeDetails });
  onCleanup(() => props.onHandle(undefined));

  const startTimer = (block: TaskBlock) =>
    fireAndForget(
      timerActions.start(block.taskId, sessionOf(block.blockId)?.id),
      'calendar.sessions.timer'
    );
  const stopTimer = () =>
    fireAndForget(timerActions.stop(), 'calendar.sessions.timer');
  const remove = (block: TaskBlock) => {
    const session = sessionOf(block.blockId);
    closeDetails();
    if (session) run(writes.remove(session, 'calendar.popover'));
  };
  const log = (block: TaskBlock) => {
    const session = sessionOf(block.blockId);
    closeDetails();
    if (session) run(writes.log(session, 'calendar.popover'));
  };
  const openTask = (block: TaskBlock) => {
    if (!block.task) return;
    closeDetails();
    taskActions.open(block.task, props.surface);
  };
  const [pendingEdit, setPendingEdit] = createSignal<{
    sessionId: string;
    start: Date;
    end: Date;
    seq: number;
  }>();
  let editSeq = 0;

  const selectedBlock = createMemo(() => {
    const blockId = selectedBlockId();
    const block = blockId ? blocksById().get(blockId) : undefined;
    if (!block) return undefined;
    const pending = pendingEdit();
    if (!pending || pending.sessionId !== block.id) return block;
    return {
      ...block,
      start: pending.start,
      end: pending.end,
      kind: pending.end <= now() ? ('missed' as const) : ('planned' as const),
    };
  });

  const editTime = (
    block: TaskBlock,
    next: SessionTimeSpan,
    field: SessionEditField
  ) => {
    const session = sessionOf(block.blockId);
    if (!session || !props.isActive()) return;
    if (sameSessionSpan({ start: block.start, end: block.end }, next)) return;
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
        'calendar.popover',
        { 'calendar.session.edit.field': field }
      );
      if (result.isErr()) toast.failure(t('calendar.sessionSaveFailed'));
      if (editSeq === seq) setPendingEdit(undefined);
    };
    fireAndForget(save(), 'calendar.sessions.edit');
  };

  createEffect(() => {
    const blockId = selectedBlockId();
    if (blockId && !reads.pending() && !blocksById().has(blockId)) {
      closeDetails();
    }
  });

  return (
    <Show when={selectedBlockId()} keyed>
      {(_blockId) => (
        <Show when={selectedBlock()}>
          {(initialBlock) => {
            const block = createMemo(
              (last: TaskBlock) => selectedBlock() ?? last,
              untrack(initialBlock)
            );
            return (
              <SessionDetailsOverlay
                anchor={() => selected()?.anchor}
                title={block().task?.title || t('calendar.untitledTask')}
                onClose={closeDetails}
                block={block()}
                when={formatEventScheduleInEnglish(
                  {
                    start: block().start.toISOString(),
                    end: block().end.toISOString(),
                    allDay: false,
                  },
                  props.timeFormat()
                )}
                timeFormat={props.timeFormat()}
                weekStartsOn={calendarView.displaySettings.weekStartsOn}
                timerSeconds={timesTask(block()) ? timer.seconds() : undefined}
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
                  if (!task || !props.isActive()) return;
                  if (blockDropsOnTaskClose(current, now())) closeDetails();
                  taskActions.complete(task, props.surface);
                }}
                onOpenTask={() => openTask(block())}
                onChangeTime={(next, field) => editTime(block(), next, field)}
                onStartTimer={() => startTimer(block())}
                onStopTimer={stopTimer}
                onLog={() => log(block())}
                onRemove={() => remove(block())}
              />
            );
          }}
        </Show>
      )}
    </Show>
  );
}
