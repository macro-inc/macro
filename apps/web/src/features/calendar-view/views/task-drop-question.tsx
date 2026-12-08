import type { CalendarGridTaskDrops } from '@app/features/calendar/components/CalendarGrid';
import { TaskDropChoices } from '@app/features/calendar/components/tasks/TaskDropChoices';
import { droppedSessionSpan } from '@app/features/calendar/core/calendar-session';
import type { CalendarTask } from '@app/features/calendar/core/calendar-task';
import type { CalendarTaskDrop } from '@app/features/calendar/core/task-drop';
import {
  type TaskDropCommand,
  type TaskDropEvent,
  type TaskDropState,
  taskDropQuestionDef,
  type WaitingTaskDrop,
} from '@app/features/calendar/core/task-drop-question';
import { whenDateLabel } from '@app/features/calendar/core/when-summary';
import type { CalendarTimeFormat } from '@app/features/calendar/types';
import {
  classifyOpenEventOutsidePress,
  handleOpenEventOutsidePress,
} from '@app/features/calendar/utils/open-event-outside-press';
import {
  formatCompactCalendarTime,
  formatCompactCalendarTimeRange,
} from '@app/features/calendar/utils/time-format';
import { formatLocale } from '@app/lib/i18n';
import { ScopedPortal } from '@core/component/ScopedPortal';
import { fireAndForget } from '@core/util/fireAndForget';
import { Popover } from '@kobalte/core/popover';
import { createSolidMachine } from '@macro-inc/machine/solid';
import { format, isSameDay } from 'date-fns';
import { createSignal, createUniqueId, onCleanup, Show } from 'solid-js';

type DropSpan = { start: Date; end: Date };

/** What a dropped task's question reads and writes. */
export interface TaskDropCapabilities<
  Task extends CalendarTask = CalendarTask,
> {
  /** A task the Tasks list shows, by id. */
  task: (taskId: string, signal: AbortSignal) => Promise<Task | undefined>;
  /** Plans the span; resolves to why it didn't land, if it didn't. */
  plan: (taskId: string, span: DropSpan) => Promise<string | undefined>;
  /** Why the span can't be planned, before it is sent. */
  refusal: (span: DropSpan) => string | undefined;
  /** Sets the due date to a time, or to a day's whole day; it reports its own failure. */
  setDue: (task: Task, at: Date, allDay: boolean) => Promise<void>;
}

/** A due date as the drop's choices name it: its day, and its time when it has one. */
function dueLabel(
  due: Date,
  timed: boolean,
  timeFormat: CalendarTimeFormat
): string {
  const day = whenDateLabel(format(due, 'yyyy-MM-dd'), formatLocale());
  return timed ? `${day}, ${formatCompactCalendarTime(due, timeFormat)}` : day;
}

/**
 * Tasks from the Tasks list dropped on a calendar grid. A drop on a time asks,
 * in the slot popover beside it, whether it plans an hour there or sets the
 * due date to that time, Plan time first unless the time has passed; a drop on
 * a day (the all-day row, or Month) sets the due date to that day without
 * asking. Escape, Cancel, the close button or a press outside leave the task
 * as it was. It renders only the question, and hands the grid the rest
 * through `onHandle`.
 */
export function TaskDropQuestion<Task extends CalendarTask>(props: {
  capabilities: TaskDropCapabilities<Task>;
  timeFormat: CalendarTimeFormat;
  /** The area the question stays inside. */
  boundary?: () => HTMLElement | undefined;
  /** Where the keyboard goes back to once the question closes. */
  returnFocus: () => HTMLElement | undefined;
  onHandle: (handle: CalendarGridTaskDrops | undefined) => void;
}) {
  const capabilities = props.capabilities;
  const titleId = createUniqueId();
  const [slot, setSlot] = createSignal<HTMLElement>();
  const machine = createSolidMachine<
    TaskDropState<Task>,
    TaskDropEvent<Task>,
    TaskDropCommand<Task>
  >({
    initial: { t: 'closed' },
    def: taskDropQuestionDef<Task>(),
    scopes: {
      loading: (state, dispatch) => {
        const request = new AbortController();
        const cancel = (event: KeyboardEvent) => {
          if (event.key !== 'Escape') return;
          event.preventDefault();
          dispatch({ t: 'close' });
        };
        document.addEventListener('keydown', cancel, true);
        const readTask = async () => {
          const task = await capabilities.task(
            state.drop.taskId,
            request.signal
          );
          if (request.signal.aborted) return;
          dispatch({
            t: 'loaded',
            task,
            planRefused: !!capabilities.refusal(
              droppedSessionSpan(state.drop.date)
            ),
          });
        };
        fireAndForget(readTask(), 'calendar.task.drop');
        return () => {
          request.abort();
          document.removeEventListener('keydown', cancel, true);
        };
      },
      planning: (state, dispatch) => {
        let active = true;
        const planTask = async () => {
          const failure = await capabilities.plan(
            state.drop.task.id,
            droppedSessionSpan(state.drop.start)
          );
          if (active) dispatch({ t: 'planned', failure });
        };
        fireAndForget(planTask(), 'calendar.task.drop');
        return () => {
          active = false;
        };
      },
    },
    execute: (command) => {
      fireAndForget(
        capabilities.setDue(command.task, command.at, command.allDay),
        'calendar.task.drop'
      );
    },
  });
  const waiting = () => {
    const state = machine.state();
    return state.t === 'choosing' || state.t === 'planning'
      ? { ...state.drop, saving: state.t === 'planning' }
      : undefined;
  };
  const close = () => {
    machine.dispatch({ t: 'close' });
    setSlot(undefined);
  };
  const confirm = () => machine.dispatch({ t: 'confirm' });

  props.onHandle({
    drop: (drop: CalendarTaskDrop) => {
      setSlot(undefined);
      machine.dispatch({ t: 'drop', drop });
    },
    get pending() {
      const drop = waiting();
      return drop
        ? {
            taskId: drop.task.id,
            title: drop.task.title,
            start: drop.start,
            choice: drop.choice,
            saving: drop.saving,
          }
        : undefined;
    },
    mounted: (element) => {
      if (waiting()) setSlot(element);
    },
  });
  onCleanup(() => {
    close();
    props.onHandle(undefined);
  });

  const planWhen = (drop: WaitingTaskDrop<Task>) => {
    const span = droppedSessionSpan(drop.start);
    if (isSameDay(span.start, span.end)) {
      const day = dueLabel(span.start, false, props.timeFormat);
      const time = formatCompactCalendarTimeRange(
        span.start,
        span.end,
        props.timeFormat
      );
      return `${day}, ${time}`;
    }
    return `${dueLabel(span.start, true, props.timeFormat)} – ${dueLabel(span.end, true, props.timeFormat)}`;
  };
  const previousDue = (task: CalendarTask) =>
    task.due ? dueLabel(task.due, task.timed, props.timeFormat) : undefined;
  const anchorRect = () => {
    const element = slot();
    return element?.isConnected ? element.getBoundingClientRect() : undefined;
  };

  return (
    <Show when={slot() === undefined ? undefined : waiting()}>
      {(drop) => (
        <Popover
          open
          placement="right-start"
          boundary={() => props.boundary?.() ?? 'clippingAncestors'}
          overflowPadding={16}
          gutter={8}
          flip="left-start"
          slide
          overlap
          getAnchorRect={anchorRect}
        >
          <ScopedPortal scope="global">
            <Popover.Content
              data-calendar-task-drop=""
              aria-labelledby={titleId}
              class="portal-scope menu-surface z-modal flex min-h-0 flex-col overflow-visible rounded-3xl outline-none"
              style={{ width: '476px', 'max-width': 'calc(100vw - 32px)' }}
              onOpenAutoFocus={(event) => event.preventDefault()}
              onEscapeKeyDown={(event) => {
                event.preventDefault();
                close();
              }}
              onCloseAutoFocus={(event) => {
                event.preventDefault();
                props.returnFocus()?.focus({ preventScroll: true });
              }}
              onInteractOutside={(event) => {
                // Focus handoffs don't answer the question; presses and Escape do.
                if (event.detail.originalEvent.type === 'focusin') {
                  event.preventDefault();
                  return;
                }
                if (
                  classifyOpenEventOutsidePress(event.detail.originalEvent) ===
                  'close-without-creating'
                )
                  handleOpenEventOutsidePress(event);
                close();
              }}
              onKeyDown={(event: KeyboardEvent) => {
                if (event.key !== 'Enter' || event.isComposing) return;
                if (event.target instanceof HTMLButtonElement) return;
                event.preventDefault();
                confirm();
              }}
            >
              <TaskDropChoices
                titleId={titleId}
                title={drop().task.title}
                choice={drop().choice}
                onChoose={(choice) => machine.dispatch({ t: 'choose', choice })}
                planRefusal={capabilities.refusal(
                  droppedSessionSpan(drop().start)
                )}
                planWhen={planWhen(drop())}
                due={{
                  next: dueLabel(drop().start, true, props.timeFormat),
                  previous: previousDue(drop().task),
                }}
                error={drop().error}
                pending={drop().saving}
                onCancel={close}
                onConfirm={confirm}
              />
            </Popover.Content>
          </ScopedPortal>
        </Popover>
      )}
    </Show>
  );
}
