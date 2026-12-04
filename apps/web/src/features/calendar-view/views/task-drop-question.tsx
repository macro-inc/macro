import { formatClockTime } from '@app/components/date-time-range/clock-format';
import type { CalendarGridTaskDrops } from '@app/features/calendar/components/CalendarGrid';
import { TaskDropChoices } from '@app/features/calendar/components/tasks/TaskDropChoices';
import { droppedSessionSpan } from '@app/features/calendar/core/calendar-session';
import type { CalendarTask } from '@app/features/calendar/core/calendar-task';
import type {
  CalendarTaskDrop,
  TaskDropChoice,
} from '@app/features/calendar/core/task-drop';
import {
  whenDateLabel,
  whenSummary,
} from '@app/features/calendar/core/when-summary';
import type { CalendarTimeFormat } from '@app/features/calendar/types';
import {
  classifyOpenEventOutsidePress,
  handleOpenEventOutsidePress,
} from '@app/features/calendar/utils/open-event-outside-press';
import { formatLocale } from '@app/lib/i18n';
import { ScopedPortal } from '@core/component/ScopedPortal';
import { fireAndForget } from '@core/util/fireAndForget';
import { Popover } from '@kobalte/core/popover';
import { format } from 'date-fns';
import { createSignal, createUniqueId, onCleanup, Show } from 'solid-js';

type DropSpan = { start: Date; end: Date };

/** What a dropped task's question reads and writes. */
export interface TaskDropCapabilities {
  /** A task the Tasks list shows, by id. */
  task: (taskId: string) => CalendarTask | undefined;
  /** Plans the span; resolves to why it didn't land, if it didn't. */
  plan: (taskId: string, span: DropSpan) => Promise<string | undefined>;
  /** Why the span can't be planned, before it is sent. */
  refusal: (span: DropSpan) => string | undefined;
  /** Sets the due date to a time, or to a day's whole day; it reports its own failure. */
  setDue: (taskId: string, at: Date, allDay: boolean) => Promise<void>;
}

/** A task dropped on a time, waiting for Plan time or Due date. */
type WaitingDrop = {
  task: CalendarTask;
  start: Date;
  choice: TaskDropChoice;
  saving: boolean;
  error?: string;
};

const LOCAL_MINUTE = "yyyy-MM-dd'T'HH:mm";

/** A due date as the drop's choices name it: its day, and its time when it has one. */
function dueLabel(
  due: Date,
  timed: boolean,
  timeFormat: CalendarTimeFormat
): string {
  const day = whenDateLabel(format(due, 'yyyy-MM-dd'), formatLocale());
  return timed ? `${day}, ${formatClockTime(due, timeFormat, true)}` : day;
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
export function TaskDropQuestion(props: {
  capabilities: TaskDropCapabilities;
  timeFormat: CalendarTimeFormat;
  /** The area the question stays inside. */
  boundary?: () => HTMLElement | undefined;
  /** Where the keyboard goes back to once the question closes. */
  returnFocus: () => HTMLElement | undefined;
  onHandle: (handle: CalendarGridTaskDrops | undefined) => void;
}) {
  const capabilities = props.capabilities;
  const titleId = createUniqueId();
  const [waiting, setWaiting] = createSignal<WaitingDrop>();
  const [slot, setSlot] = createSignal<HTMLElement>();

  const close = () => {
    setWaiting(undefined);
    setSlot(undefined);
  };
  const setDue = (taskId: string, at: Date, allDay: boolean) =>
    fireAndForget(
      capabilities.setDue(taskId, at, allDay),
      'calendar.task.drop'
    );

  const plan = async (drop: WaitingDrop) => {
    const saving = { ...drop, saving: true, error: undefined };
    setWaiting(saving);
    const failure = await capabilities.plan(
      drop.task.id,
      droppedSessionSpan(drop.start)
    );
    // Closed or dropped again while the plan was out: the question moved on.
    if (waiting() !== saving) return;
    if (failure) {
      setWaiting({ ...drop, saving: false, error: failure });
      return;
    }
    close();
  };

  const confirm = () => {
    const drop = waiting();
    if (!drop || drop.saving) return;
    if (drop.choice === 'plan') {
      fireAndForget(plan(drop), 'calendar.task.drop');
      return;
    }
    close();
    setDue(drop.task.id, drop.start, false);
  };

  props.onHandle({
    drop: (drop: CalendarTaskDrop) => {
      const task = capabilities.task(drop.taskId);
      if (!task) return;
      close();
      if (drop.allDay) {
        setDue(task.id, drop.date, true);
        return;
      }
      const refused = capabilities.refusal(droppedSessionSpan(drop.date));
      setWaiting({
        task,
        start: drop.date,
        choice: refused ? 'due' : 'plan',
        saving: false,
      });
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
  onCleanup(() => props.onHandle(undefined));

  const planWhen = (drop: WaitingDrop) => {
    const span = droppedSessionSpan(drop.start);
    return whenSummary(
      format(span.start, LOCAL_MINUTE),
      format(span.end, LOCAL_MINUTE),
      false,
      props.timeFormat,
      formatLocale(),
      ', '
    );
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
              class="portal-scope menu-surface z-modal flex min-h-0 flex-col overflow-visible rounded-3xl shadow-lg outline-none"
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
                onChoose={(choice) =>
                  setWaiting(
                    (current) =>
                      current && { ...current, choice, error: undefined }
                  )
                }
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
