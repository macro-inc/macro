import { createDeviceTimeZone } from '@app/features/calendar-time-zone/device-time-zone';
import {
  FullCalendar,
  type FullCalendarContextValue,
  useFullCalendar,
} from '@app/lib/fullcalendar-solid';
import { formatLocale, type PluralKey, t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import type {
  CalendarOptions,
  DateSelectArg,
  DatesSetArg,
  EventClickArg,
  EventContentArg,
  EventDropArg,
  EventInput,
} from '@fullcalendar/core';
import dayGridPlugin from '@fullcalendar/daygrid';
import type {
  DateClickArg,
  EventResizeDoneArg,
} from '@fullcalendar/interaction';
import interactionPlugin from '@fullcalendar/interaction';
import timeGridPlugin from '@fullcalendar/timegrid';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  Match,
  onCleanup,
  Show,
  Switch,
  untrack,
} from 'solid-js';
import {
  ALL_DAY_ROW_EVENT_HEIGHT,
  ALL_DAY_ROW_MAX_HEIGHT,
  ALL_DAY_ROW_MAX_LANES,
  ALL_DAY_ROW_MIN_HEIGHT,
} from '../core/all-day-row';
import { calendarEventColorStyle } from '../core/calendar-color';
import {
  type CalendarSessionBlock,
  draggedTaskOf,
  isSessionBlockId,
  sessionClassNames,
} from '../core/calendar-session';
import {
  type CalendarTask,
  taskDueFlagId,
  taskDueGridSpan,
  taskIdOfDueFlag,
} from '../core/calendar-task';
import { CALENDAR_SLOT_MINUTES } from '../core/composer-timing';
import { DAY_DRAFT_ID, type DayDraftRangeBinding } from '../core/day-draft';
import {
  type CalendarTaskDrop,
  type CalendarTaskDropPreview,
  isTaskDropPreviewId,
  TASK_DROP_DUE_ID,
  TASK_DROP_SLOT_ID,
  taskDropPreviewEvents,
} from '../core/task-drop';
import { useTimeGridOpeningScroll } from '../hooks/use-time-grid-opening-scroll';
import { createGridEventInteraction } from '../primitives/create-grid-event-interaction';
import { dispatchDayDraftTimeChange } from '../primitives/dispatch-day-draft-time-change';
import {
  type CalendarEvent,
  type CalendarGridPeriodView,
  type CalendarTimeFormat,
  type CalendarWeekStart,
  mapCalendarEventToFullCalendar,
} from '../types';
import { isSameLocalDate } from '../utils/calendar-date';
import { isKeyboardActivation } from '../utils/composer-focus';
import {
  type CalendarEventTimeChange,
  type CalendarEventTimeLock,
  calendarEventRenderId,
  calendarEventRenderIds,
  calendarEventTimeLock,
} from '../utils/event-interaction';
import { dayDraftSelectionPlugin } from '../utils/fullcalendar-day-draft';
import {
  isMultiDaySelectionPreview,
  multiDaySelectionRenderingPlugin,
} from '../utils/fullcalendar-multi-day-selection';
import { taskDayDragRenderingPlugin } from '../utils/fullcalendar-task-day-drag';
import { intlTimeZonePlugin } from '../utils/fullcalendar-time-zone';
import {
  CALENDAR_TIME_FORMAT_OPTIONS,
  formatCalendarTime,
  formatCompactCalendarTime,
} from '../utils/time-format';
import { TIME_GRID_OPENING_SCROLL_TIME } from '../utils/time-grid-scroller';
import { mergeWorkingLocationEvents } from '../utils/working-location-events';
import { DayDraftContent } from './DayDraftContent';
import { EventContent } from './EventContent';
import { LockedEventDragFeedback } from './LockedEventDragFeedback';
import {
  SessionBlockContent,
  SessionDragPreview,
} from './sessions/SessionBlockContent';
import {
  TaskDueChip,
  TaskDueFlag,
  TaskDuePreviewChip,
  TaskDuePreviewPin,
  TaskDueTimedMarker,
} from './tasks/TaskDueChip';
import '../calendar.css';

const TASK_DUE_RANK = 'taskDueRank';
/**
 * FullCalendar's own order (start, longest first, title), after one step:
 * calendar events before task due flags, so a day's flags take only the
 * lanes its events leave and are the first to fold into "+N more" (the link
 * itself still takes a lane once the row overflows). FullCalendar sorts an
 * item without a field after one with it, so the flags' rank runs descending
 * and only they carry it.
 */
const EVENT_ORDER = `-${TASK_DUE_RANK},start,-duration,allDay,title`;

function setCalendarEventColor(el: HTMLElement, event: CalendarEvent) {
  for (const [name, value] of Object.entries(
    calendarEventColorStyle(event.calendar, event.color)
  )) {
    if (value === undefined) el.style.removeProperty(name);
    else el.style.setProperty(name, value);
  }
}

/**
 * A count message FullCalendar can format while it renders, outside Solid.
 * Reading the message here, in the memo that passes it on, makes a new
 * function when the language or its loaded messages change, so the option
 * resets and the links redraw.
 */
function countMessage(key: PluralKey): (count: number) => string {
  t(key, { count: 0 });
  return (count) => t(key, { count });
}

function CurrentTimeAxisIndicator(props: {
  date: Date;
  timeFormat: CalendarTimeFormat;
  timeZone: string;
}) {
  return (
    <span class="calendar-now-axis-indicator">
      <span
        class="calendar-now-time"
        data-axis-label={formatCompactCalendarTime(
          props.date,
          props.timeFormat,
          false,
          props.timeZone
        )}
      >
        {formatCalendarTime(props.date, props.timeFormat, props.timeZone)}
      </span>
    </span>
  );
}

interface CalendarChipContentProps {
  renderProps: EventContentArg;
  eventByRenderId: (id: string) => CalendarEvent | undefined;
  tasksById: Accessor<ReadonlyMap<string, CalendarTask>>;
  taskDues?: CalendarGridTaskDues;
  sessionsById: Accessor<ReadonlyMap<string, CalendarSessionBlock>>;
  taskSessions?: CalendarGridTaskSessions;
  selectedEventId?: string;
  timeFormat: CalendarTimeFormat;
  timeZone: string;
  isNarrow: boolean;
  showTimedDueCheck: boolean;
}

/**
 * A chip's content. It stays mounted while FullCalendar redraws the week for
 * a change to any event, so everything it shows is read reactively and an
 * unchanged event keeps its DOM.
 */
/** Keep the last defined value while a non-keyed `<Show>`/`<Match>` tears down. */
function retainDefined<T>(
  source: Accessor<T | undefined>,
  initial: Accessor<T>
): Accessor<T> {
  return createMemo((last: T) => source() ?? last, untrack(initial));
}

function CalendarChipContent(props: CalendarChipContentProps) {
  const taskId = createMemo(() => taskIdOfDueFlag(props.renderProps.event.id));
  const taskDue = createMemo(() => {
    const id = taskId();
    const task = id === undefined ? undefined : props.tasksById().get(id);
    const dues = props.taskDues;
    return id !== undefined && task && dues ? { id, task, dues } : undefined;
  });
  const session = createMemo(() => {
    const block = props.sessionsById().get(props.renderProps.event.id);
    const sessions = props.taskSessions;
    return block && sessions ? { block, sessions } : undefined;
  });
  const event = createMemo(() =>
    props.eventByRenderId(calendarEventRenderId(props.renderProps.event))
  );
  const isSelectionPreview = () =>
    isMultiDaySelectionPreview(props.renderProps.event) ||
    (props.renderProps.isMirror &&
      !props.renderProps.isDragging &&
      !props.renderProps.isResizing);

  return (
    <Switch>
      <Match when={taskId() !== undefined}>
        <Show when={taskDue()}>
          {(initialDue) => {
            const due = retainDefined(taskDue, initialDue);
            const dueDate = createMemo(() =>
              !props.renderProps.event.allDay &&
              props.renderProps.view.type !== 'dayGridMonth'
                ? due().task.due
                : undefined
            );
            return (
              <Show
                when={dueDate()}
                fallback={
                  <TaskDueChip
                    showCheck={props.showTimedDueCheck}
                    task={due().task}
                    overdue={due().dues.isOverdue(due().id)}
                    canComplete={due().dues.canComplete(due().id)}
                    onComplete={() => due().dues.complete(due().id)}
                    timeText={
                      due().task.timed && due().task.due
                        ? formatCompactCalendarTime(
                            due().task.due!,
                            props.timeFormat,
                            true,
                            props.timeZone
                          )
                        : undefined
                    }
                  />
                }
              >
                {(initialDueAt) => {
                  const dueAt = retainDefined(dueDate, initialDueAt);
                  return (
                    <TaskDueTimedMarker
                      task={due().task}
                      timeText={formatCompactCalendarTime(
                        dueAt(),
                        props.timeFormat,
                        true,
                        props.timeZone
                      )}
                      overdue={due().dues.isOverdue(due().id)}
                      showCheck={props.showTimedDueCheck}
                      canComplete={due().dues.canComplete(due().id)}
                      onComplete={() => due().dues.complete(due().id)}
                    />
                  );
                }}
              </Show>
            );
          }}
        </Show>
      </Match>
      <Match when={session()}>
        {(initialSession) => {
          const current = retainDefined(session, initialSession);
          return (
            <SessionBlockContent
              block={current().block}
              renderProps={props.renderProps}
              isSelected={
                current().sessions.selectedBlockId === current().block.blockId
              }
              timeFormat={props.timeFormat}
              timeZone={props.timeZone}
              isNarrow={props.isNarrow}
              canComplete={current().sessions.canComplete(
                current().block.blockId
              )}
              onComplete={() =>
                current().sessions.complete(current().block.blockId)
              }
              timerSeconds={current().sessions.timerSeconds(
                current().block.blockId
              )}
            />
          );
        }}
      </Match>
      <Match
        when={
          props.renderProps.event.id === TASK_DROP_DUE_ID &&
          !props.renderProps.event.allDay
        }
      >
        <TaskDuePreviewPin
          title={props.renderProps.event.title}
          timeText={
            props.renderProps.event.start
              ? formatCompactCalendarTime(
                  props.renderProps.event.start,
                  props.timeFormat,
                  true,
                  props.timeZone
                )
              : undefined
          }
        />
      </Match>
      <Match
        when={
          props.renderProps.event.id === TASK_DROP_DUE_ID ||
          (props.renderProps.event.allDay &&
            draggedTaskOf(props.renderProps.event.extendedProps) !== undefined)
        }
      >
        <TaskDuePreviewChip title={props.renderProps.event.title} />
      </Match>
      <Match
        when={
          props.renderProps.event.id === TASK_DROP_SLOT_ID ||
          draggedTaskOf(props.renderProps.event.extendedProps) !== undefined
        }
      >
        <SessionDragPreview
          title={props.renderProps.event.title}
          renderProps={props.renderProps}
          timeFormat={props.timeFormat}
          timeZone={props.timeZone}
        />
      </Match>
      <Match when={props.renderProps.event.id === DAY_DRAFT_ID}>
        <DayDraftContent renderProps={props.renderProps} />
      </Match>
      <Match when={!event() && isSelectionPreview()}>
        <div class="calendar-event-selection-preview flex h-full min-w-0 flex-col overflow-hidden px-1 py-0.5 text-xs leading-tight">
          <span class="truncate font-semibold">{t('calendar.newEvent')}</span>
          <Show when={props.renderProps.timeText}>
            <span class="truncate">{props.renderProps.timeText}</span>
          </Show>
        </div>
      </Match>
      <Match when={event()}>
        {(initialEvent) => {
          const current = retainDefined(event, initialEvent);
          return (
            <EventContent
              event={current()}
              renderProps={props.renderProps}
              isSelected={
                props.selectedEventId !== undefined &&
                calendarEventRenderIds(props.renderProps.event).includes(
                  props.selectedEventId
                )
              }
              timeFormat={props.timeFormat}
              timeZone={props.timeZone}
              isNarrow={props.isNarrow}
            />
          );
        }}
      </Match>
    </Switch>
  );
}

export interface CalendarGridHandle extends FullCalendarContextValue {
  element: Accessor<HTMLDivElement | undefined>;
  eventElements: Map<string, HTMLElement>;
  chipMounts: Accessor<undefined>;
}

export interface CalendarGridSettings {
  initialView: CalendarGridPeriodView;
  /** Consecutive visible days for time-grid embeds. */
  dayCount?: number;
  showDayHeaders?: boolean;
  showAllDaySlot?: boolean;
  /** Hide the all-day axis label for the phone's external hour gutter. */
  compactAllDaySlot?: boolean;
  /** Show the inline completion checkbox on timed due pins (off on touch so taps open the task). */
  showTimedDueCheck?: boolean;
  showWeekends: boolean;
  weekStartsOn: CalendarWeekStart;
  timeFormat: CalendarTimeFormat;
  useNarrowDayHeaders: boolean;
  useNarrowEventContent: boolean;
}

export interface CalendarGridSelection {
  color: string;
  eventId?: string;
  onDateSelect?: (selection: DateSelectArg) => void;
  onDateClick?: (selection: DateClickArg) => void;
  onEventSelect?: (
    event: CalendarEvent,
    element: HTMLElement,
    keyboard?: boolean
  ) => void;
  /** The selected event's chip mounted, replacing the element it had. */
  onSelectedEventMount?: (event: CalendarEvent, element: HTMLElement) => void;
}

/** Tasks flagged on their due day in the all-day row, and what they do. */
export interface CalendarGridTaskDues {
  tasks: readonly CalendarTask[];
  isOverdue: (taskId: string) => boolean;
  canComplete: (taskId: string) => boolean;
  complete: (taskId: string) => void;
  open: (taskId: string, anchor?: HTMLElement) => void;
  mounted?: (taskId: string, anchor: HTMLElement) => void;
}

/** A planned block moved or resized; a copy plans a new one beside it. */
export interface CalendarGridSessionChange {
  start: Date;
  end: Date;
  copy: boolean;
  /** Puts the block back where it was, for a change that did not land. */
  revert: () => void;
}

/** A task's planned, missed and logged time on the grid, and what it does. */
export interface CalendarGridTaskSessions {
  blocks: readonly CalendarSessionBlock[];
  /** Currently selected block id, for highlight and visible resize handles. */
  selectedBlockId?: string;
  /** Whether a task dropped from the Tasks list can be planned here. */
  canPlan: boolean;
  canComplete: (blockId: string) => boolean;
  complete: (blockId: string) => void;
  /** The running timer's count, in seconds, on the block it is timing. */
  timerSeconds: (blockId: string) => number | undefined;
  select: (blockId: string, element: HTMLElement) => void;
  /** A block's chip mounted, replacing the element it had. */
  mounted: (blockId: string, element: HTMLElement) => void;
  change: (blockId: string, change: CalendarGridSessionChange) => void;
}

/** Tasks from the Tasks list dropped on the grid, and the drop waiting on a choice. */
export interface CalendarGridTaskDrops {
  /** A task dropped on a time, or on a day (the all-day row, or Month). */
  drop: (drop: CalendarTaskDrop) => void;
  /** The drop waiting for its choice, drawn where the choice would put it. */
  pending: CalendarTaskDropPreview | undefined;
  /** The waiting drop's slot mounted, for its choices to sit beside. */
  mounted: (element: HTMLElement) => void;
}

export interface CalendarGridProps {
  initialDate: Date;
  initialScrollTop?: number;
  events: CalendarEvent[];
  eventsById: Map<string, CalendarEvent>;
  settings: CalendarGridSettings;
  selection: CalendarGridSelection;
  /** Rendered occurrence ids that should visually stand out from nearby events. */
  emphasizedEventIds?: ReadonlySet<string>;
  /** Event ids whose chips cannot be dragged or resized. */
  immovableEventIds?: ReadonlySet<string>;
  /** The unsaved phone Day-slot event is not part of persisted occurrence data. */
  dayDraft?: DayDraftRangeBinding;
  /** The transient edited occurrence or new draft, never a persisted mutation target. */
  composerPreviewId?: string;
  taskDues?: CalendarGridTaskDues;
  taskSessions?: CalendarGridTaskSessions;
  taskDrops?: CalendarGridTaskDrops;
  eventTimeChangePending?: boolean;
  onDatesSet?: (info: DatesSetArg) => void;
  onEventInteractionChange?: (active: boolean) => void;
  onEventTimeChange?: (
    change: CalendarEventTimeChange,
    event: CalendarEvent | undefined
  ) => void;
  children?: (handle: CalendarGridHandle) => JSX.Element;
}

function CalendarGridHost(props: {
  selectionColor: string;
  initialScrollTop?: number;
  eventElements: Map<string, HTMLElement>;
  chipMounts: Accessor<undefined>;
  onPress: (event: MouseEvent | TouchEvent) => void;
  lockOf: (chip: HTMLElement) => CalendarEventTimeLock | undefined;
  children?: CalendarGridProps['children'];
}) {
  const calendar = useFullCalendar();
  const [element, setElement] = createSignal<HTMLDivElement>();

  useTimeGridOpeningScroll(element, calendar.api, () => props.initialScrollTop);

  const handle: CalendarGridHandle = {
    api: calendar.api,
    dateInfo: calendar.dateInfo,
    element,
    eventElements: props.eventElements,
    chipMounts: props.chipMounts,
  };

  return (
    <>
      <div
        class="calendar-view size-full min-w-0 min-h-0 overflow-hidden"
        on:mousedown={{ capture: true, handleEvent: props.onPress }}
        on:touchstart={{
          capture: true,
          passive: true,
          handleEvent: props.onPress,
        }}
      >
        <FullCalendar.Host
          tabIndex={-1}
          ref={setElement}
          style={{
            '--calendar-selection-color': props.selectionColor,
            '--calendar-all-day-min-height': `${ALL_DAY_ROW_MIN_HEIGHT}px`,
            '--calendar-all-day-max-height': `${ALL_DAY_ROW_MAX_HEIGHT}px`,
            '--calendar-all-day-event-height': `${ALL_DAY_ROW_EVENT_HEIGHT}px`,
          }}
          class="calendar-view-host size-full min-w-0 min-h-0 overflow-hidden"
        />
      </div>
      <LockedEventDragFeedback
        host={element()}
        lockOf={props.lockOf}
        longPressDelay={() => {
          // The hold a finger takes to lift an event that moves.
          const api = calendar.api();
          return (
            api?.getOption('eventLongPressDelay') ??
            api?.getOption('longPressDelay')
          );
        }}
      />
      {props.children?.(handle)}
    </>
  );
}

/** Query-free, single-page calendar grid. */
export function CalendarGrid(props: CalendarGridProps) {
  // FullCalendar consumes these only at construction; later dates use gotoDate.
  const initialView = untrack(() => props.settings.initialView);
  const initialDate = untrack(() => props.initialDate);
  const deviceZone = createDeviceTimeZone();
  const timeZone = createMemo(() => deviceZone() ?? 'UTC');
  const customViewRange = createMemo(
    (): NonNullable<CalendarOptions['views']> => {
      const dayCount = props.settings.dayCount;
      if (dayCount === undefined) return {};
      const duration = { days: dayCount };
      return { timeGridWeek: { duration }, timeGridDay: { duration } };
    }
  );
  const mappedEvents = createMemo<EventInput[]>(() => {
    const activeTimeZone = timeZone();
    return mergeWorkingLocationEvents(props.events).map(
      ({ event, occurrenceIds }) => {
        const mapped = mapCalendarEventToFullCalendar(event, activeTimeZone);
        const emphasized = occurrenceIds.some((id) =>
          props.emphasizedEventIds?.has(id)
        );
        const preview =
          props.composerPreviewId !== undefined &&
          occurrenceIds.includes(props.composerPreviewId);
        const classNames = [
          ...(preview ? ['calendar-composer-preview'] : []),
          ...(emphasized ? ['calendar-event-emphasized'] : []),
          ...(event.eventType === 'out_of_office'
            ? ['calendar-event-out-of-office']
            : []),
        ];
        const movable =
          !preview &&
          props.onEventTimeChange !== undefined &&
          !props.immovableEventIds?.has(event.eventId);
        return {
          ...mapped,
          classNames: classNames.length > 0 ? classNames : undefined,
          startEditable: movable ? mapped.startEditable : false,
          durationEditable: movable ? mapped.durationEditable : false,
          extendedProps:
            occurrenceIds.length > 1
              ? { ...mapped.extendedProps, mergedOccurrenceIds: occurrenceIds }
              : mapped.extendedProps,
        };
      }
    );
  });
  const interaction = createGridEventInteraction((active) =>
    props.onEventInteractionChange?.(active)
  );
  const renderedById = interaction.hold(() => props.eventsById);
  const eventByRenderId = (id: string) => renderedById().get(id);

  const eventElements = new Map<string, HTMLElement>();
  // Every mounted piece of an event: one spanning weeks has one per row.
  const chipEventIds = new Map<HTMLElement, string>();
  const [chipMounts, notifyChipMount] = createSignal(undefined, {
    equals: false,
  });

  // A chip keeps its element across data changes, so a calendar color change
  // recolors it here rather than through a remount. The map is read before
  // the loop because the element map is empty on the first run and the
  // effect would otherwise never subscribe.
  createEffect(() => {
    const eventsById = renderedById();
    for (const [el, id] of chipEventIds) {
      const event = eventsById.get(id);
      if (event) setCalendarEventColor(el, event);
    }
  });
  const moreLinkText = createMemo(() => countMessage('calendar.moreEvents'));
  const moreLinkHint = createMemo(() =>
    countMessage('calendar.showMoreEvents')
  );
  const views = createMemo(() => ({
    dayGridMonth: { dayMaxEvents: true },
    timeGrid: { dayMaxEventRows: ALL_DAY_ROW_MAX_LANES },
    timeGridThreeDay: {
      type: 'timeGrid',
      duration: { days: 3 },
      dateIncrement: { days: 3 },
      dateAlignment: 'day',
    },
    ...customViewRange(),
  }));
  const dateIncrement = createMemo(() =>
    props.settings.dayCount === undefined
      ? undefined
      : { days: props.settings.dayCount }
  );
  const dayHeaderFormat = createMemo(() => ({
    weekday: props.settings.useNarrowDayHeaders
      ? ('narrow' as const)
      : ('short' as const),
  }));
  const tasksById = createMemo(
    () => new Map((props.taskDues?.tasks ?? []).map((task) => [task.id, task]))
  );
  // Whole-day due flags sit in the all-day lane; timed due tasks pin to their
  // hour on the time grid. Neither drags or resizes.
  const replacedDue = createMemo(() => {
    const pending = props.taskDrops?.pending;
    return pending?.choice === 'due' ? pending.taskId : undefined;
  });
  const taskEvents = createMemo<EventInput[]>(() => {
    const tasks = props.taskDues?.tasks ?? [];
    const replaced = replacedDue();
    return tasks.flatMap((task, index) => {
      const span = taskDueGridSpan(task);
      if (!span) return [];
      const classNames = [
        'calendar-task-due',
        ...(!span.allDay ? ['calendar-task-due-timed'] : []),
        ...(task.id === replaced ? ['calendar-task-due-replaced'] : []),
      ];
      return [
        {
          id: taskDueFlagId(task.id),
          title: task.title,
          start: span.start,
          ...(span.end ? { end: span.end } : {}),
          allDay: span.allDay,
          interactive: true,
          editable: false,
          startEditable: false,
          durationEditable: false,
          classNames,
          extendedProps: { [TASK_DUE_RANK]: tasks.length - index },
        },
      ];
    });
  });
  const sessionsById = createMemo(
    () =>
      new Map(
        (props.taskSessions?.blocks ?? []).map((block) => [
          block.blockId,
          block,
        ])
      )
  );
  // Planned blocks drag and resize like events; logged time and a closed
  // task's time stay put.
  const sessionEvents = createMemo<EventInput[]>(() =>
    (props.taskSessions?.blocks ?? []).map((block) => ({
      id: block.blockId,
      title: block.task?.title ?? '',
      start: block.start,
      end: block.end,
      allDay: false,
      interactive: true,
      startEditable: block.movable,
      durationEditable: block.movable,
      classNames: sessionClassNames(block.kind),
    }))
  );
  const renderedSessions = interaction.hold(sessionsById);
  const dropPreviewEvents = createMemo<EventInput[]>(() => {
    const pending = props.taskDrops?.pending;
    return pending ? taskDropPreviewEvents(pending) : [];
  });
  const [refresh, refreshEvents] = createSignal(undefined, { equals: false });
  const events = createMemo(() => {
    refresh();
    const draft = props.dayDraft;
    const range = draft?.range();
    return [
      ...mappedEvents(),
      ...taskEvents(),
      ...sessionEvents(),
      ...dropPreviewEvents(),
      ...(draft && range
        ? [
            {
              id: DAY_DRAFT_ID,
              ...range,
              startEditable: false,
              durationEditable: draft.canResize(),
              classNames: ['calendar-day-draft'],
            },
          ]
        : []),
    ];
  });
  // Any part of this array can replace the store FullCalendar is dragging from.
  const renderedEvents = interaction.hold(events);
  // Only a grid that moves events explains why one won't; the composer's
  // preview is left alone, as it is on click.
  const timeLockOf = (chip: HTMLElement) => {
    if (
      !props.onEventTimeChange ||
      chip.classList.contains('fc-event-draggable') ||
      chip.classList.contains('calendar-composer-preview')
    )
      return undefined;
    const id = chipEventIds.get(chip);
    if (id === undefined) return undefined;
    const event = eventByRenderId(id);
    return event ? calendarEventTimeLock(event, timeZone()) : undefined;
  };
  const handleEventClick = ({ el, event, jsEvent }: EventClickArg) => {
    jsEvent.preventDefault();
    if (
      props.composerPreviewId !== undefined &&
      calendarEventRenderIds(event).includes(props.composerPreviewId)
    )
      return;
    if (isSessionBlockId(event.id)) {
      props.taskSessions?.select(event.id, el);
      return;
    }
    const taskId = taskIdOfDueFlag(event.id);
    if (taskId !== undefined) {
      props.taskDues?.open(taskId, el);
      return;
    }
    const selectedEvent = eventByRenderId(calendarEventRenderId(event));
    if (selectedEvent) {
      props.selection.onEventSelect?.(
        selectedEvent,
        el,
        isKeyboardActivation(jsEvent)
      );
    }
  };
  // Destroying the grid can itself schedule a final drop or resize.
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });

  const handleTimeChange = (change: EventDropArg | EventResizeDoneArg) => {
    if (disposed) return;
    const active = interaction.dragging();
    if (active?.el !== change.el) {
      // FullCalendar can still merge a cancelled drag on the next mouseup.
      // Reapply the live input so reverting cannot resurrect a deleted event.
      change.revert();
      refreshEvents();
      return;
    }

    const id = change.oldEvent.id;
    const moving = 'delta' in change;
    if (isSessionBlockId(id)) {
      const { start, end } = change.event;
      const sessions = props.taskSessions;
      if (!start || !end || !sessions || !sessionsById().get(id)?.movable) {
        change.revert();
        toast.failure(t('calendar.sessionSaveFailed'));
        return;
      }
      // Option-drag leaves the block where it was and plans another.
      const copy = moving && change.jsEvent.altKey;
      if (copy) change.revert();
      sessions.change(id, {
        start,
        end,
        copy,
        revert: copy ? () => undefined : change.revert,
      });
      return;
    }

    if (!change.event.start) {
      change.revert();
      toast.failure(t('calendar.updateEventFailed'));
      return;
    }
    dispatchDayDraftTimeChange(
      change,
      moving ? 'drag' : 'resize',
      active.draft === props.dayDraft ? active.draft : undefined,
      () => {
        const event = props.eventsById.get(
          calendarEventRenderId(change.oldEvent)
        );
        if (!event || event.isCancelled) {
          change.revert();
          toast.failure(t('calendar.previewEventGone'));
          return;
        }
        props.onEventTimeChange?.(change, event);
      }
    );
  };

  return (
    <FullCalendar.Root
      plugins={[
        dayGridPlugin,
        interactionPlugin,
        timeGridPlugin,
        multiDaySelectionRenderingPlugin,
        taskDayDragRenderingPlugin,
        dayDraftSelectionPlugin,
        intlTimeZonePlugin,
      ]}
      initialView={initialView}
      locale={formatLocale()}
      timeZone={timeZone()}
      initialDate={initialDate}
      dayCount={props.settings.dayCount}
      dateIncrement={dateIncrement()}
      dateAlignment={props.settings.dayCount === undefined ? undefined : 'day'}
      dayHeaders={props.settings.showDayHeaders ?? true}
      allDaySlot={props.settings.showAllDaySlot ?? true}
      height="100%"
      expandRows
      fixedWeekCount={false}
      views={views()}
      moreLinkClick="popover"
      moreLinkText={moreLinkText()}
      moreLinkHint={moreLinkHint()}
      closeHint={t('common.close')}
      eventOrder={EVENT_ORDER}
      handleWindowResize={false}
      eventClassNames={({ view }) =>
        view.type === 'dayGridMonth' ? ['calendar-month-event'] : []
      }
      allDayText={props.settings.compactAllDaySlot ? '' : t('calendar.allDay')}
      nowIndicator
      headerToolbar={false}
      scrollTime={TIME_GRID_OPENING_SCROLL_TIME}
      scrollTimeReset={false}
      weekends={props.settings.showWeekends}
      firstDay={props.settings.weekStartsOn}
      slotLabelFormat={CALENDAR_TIME_FORMAT_OPTIONS[props.settings.timeFormat]}
      eventTimeFormat={CALENDAR_TIME_FORMAT_OPTIONS[props.settings.timeFormat]}
      events={renderedEvents()}
      eventAllow={(drop, moving) => {
        if (moving && isSessionBlockId(moving.id)) return !drop.allDay;
        return moving?.id === DAY_DRAFT_ID
          ? props.dayDraft?.canResize() === true
          : props.onEventTimeChange !== undefined &&
              props.eventTimeChangePending !== true;
      }}
      dropAccept={(element) =>
        props.taskDrops !== undefined && element.matches('[data-calendar-task]')
      }
      drop={(info) => {
        const taskId = info.draggedEl.dataset.calendarTask;
        if (taskId)
          props.taskDrops?.drop({
            taskId,
            date: info.date,
            allDay: info.allDay,
          });
      }}
      eventResizableFromStart
      eventDragStart={({ el }) => interaction.start(el)}
      eventDragStop={interaction.stop}
      eventDrop={handleTimeChange}
      eventResizeStart={({ el, event }) =>
        interaction.start(
          el,
          event.id === DAY_DRAFT_ID ? props.dayDraft : undefined
        )
      }
      eventResizeStop={interaction.stop}
      eventResize={handleTimeChange}
      selectable={props.selection.onDateSelect !== undefined}
      unselectAuto={false}
      selectMirror={props.dayDraft === undefined}
      // A zero-distance selection lets a click create one snapped time slot,
      // while pointer movement still supports selecting a longer range.
      selectMinDistance={0}
      snapDuration={{ minutes: CALENDAR_SLOT_MINUTES }}
      select={(selection) => props.selection.onDateSelect?.(selection)}
      dateClick={(selection) => props.selection.onDateClick?.(selection)}
      eventClick={
        props.selection.onEventSelect || props.taskDues || props.taskSessions
          ? handleEventClick
          : undefined
      }
      eventDidMount={({ el, event, isMirror }) => {
        if (isTaskDropPreviewId(event.id)) {
          if (event.id === TASK_DROP_SLOT_ID) props.taskDrops?.mounted(el);
          return;
        }
        if (isSessionBlockId(event.id)) {
          if (!isMirror) props.taskSessions?.mounted(event.id, el);
          return;
        }
        const dueTaskId = taskIdOfDueFlag(event.id);
        if (dueTaskId !== undefined) {
          if (!isMirror) props.taskDues?.mounted?.(dueTaskId, el);
          return;
        }
        if (draggedTaskOf(event.extendedProps) !== undefined) return;
        const eventId = calendarEventRenderId(event);
        const calendarEvent = eventByRenderId(eventId);
        if (calendarEvent) setCalendarEventColor(el, calendarEvent);
        if (
          isMirror ||
          isMultiDaySelectionPreview(event) ||
          event.id === DAY_DRAFT_ID
        )
          return;

        chipEventIds.set(el, eventId);
        el.dataset.calendarEventId = eventId;
        const occurrenceIds = calendarEventRenderIds(event);
        for (const id of occurrenceIds) eventElements.set(id, el);
        const selectedId = props.selection.eventId;
        if (selectedId !== undefined && occurrenceIds.includes(selectedId)) {
          const selected = eventByRenderId(selectedId);
          if (selected) props.selection.onSelectedEventMount?.(selected, el);
        }
        notifyChipMount();
      }}
      eventWillUnmount={({ el, event, isMirror }) => {
        if (
          taskIdOfDueFlag(event.id) !== undefined ||
          isSessionBlockId(event.id) ||
          isTaskDropPreviewId(event.id) ||
          draggedTaskOf(event.extendedProps) !== undefined ||
          isMirror ||
          isMultiDaySelectionPreview(event) ||
          event.id === DAY_DRAFT_ID
        )
          return;

        chipEventIds.delete(el);
        delete el.dataset.calendarEventId;
        for (const id of calendarEventRenderIds(event)) {
          if (eventElements.get(id) === el) {
            eventElements.delete(id);
          }
        }
      }}
      datesSet={(info) => props.onDatesSet?.(info)}
      dayHeaderFormat={dayHeaderFormat()}
      dayCellClassNames={({ date, view }) =>
        isSameLocalDate(date, view.calendar.getDate(), timeZone())
          ? ['calendar-day-selected']
          : []
      }
    >
      <FullCalendar.DayHeaderContent>
        {({ date, text, view }) => {
          if (
            view.type === 'timeGridWeek' ||
            view.type === 'timeGridDay' ||
            view.type === 'timeGridThreeDay'
          ) {
            return (
              <>
                <span class="calendar-day-header-weekday">{text}</span>{' '}
                <span
                  class="calendar-day-header-date"
                  classList={{
                    'calendar-day-header-date-selected': isSameLocalDate(
                      date,
                      view.calendar.getDate(),
                      timeZone()
                    ),
                  }}
                >
                  {view.calendar.formatDate(date, { day: 'numeric' })}
                </span>
              </>
            );
          }
          // Month headers carry synthetic UTC weekday markers, not local dates.
          // FullCalendar's formatter handles both those markers and dated headers.
          return text;
        }}
      </FullCalendar.DayHeaderContent>

      <FullCalendar.SlotLabelContent>
        {(slot) =>
          formatCompactCalendarTime(
            new Date(
              Date.UTC(2000, 0, 1 + slot.time.days) + slot.time.milliseconds
            ),
            props.settings.timeFormat,
            true,
            'UTC'
          )
        }
      </FullCalendar.SlotLabelContent>

      <FullCalendar.EventContent>
        {(renderProps) => (
          <CalendarChipContent
            renderProps={renderProps}
            eventByRenderId={eventByRenderId}
            tasksById={tasksById}
            taskDues={props.taskDues}
            sessionsById={renderedSessions}
            taskSessions={props.taskSessions}
            selectedEventId={props.selection.eventId}
            timeFormat={props.settings.timeFormat}
            timeZone={timeZone()}
            isNarrow={props.settings.useNarrowEventContent}
            showTimedDueCheck={props.settings.showTimedDueCheck ?? true}
          />
        )}
      </FullCalendar.EventContent>

      <FullCalendar.MoreLinkContent>
        {({ text, shortText }) => (
          <span class="calendar-more-link-content">
            <span class="calendar-more-text">{text}</span>
            <span class="calendar-more-short-text" aria-hidden="true">
              {shortText}
            </span>
            <TaskDueFlag
              overdue={false}
              label={t('calendar.moreIncludesTasksDue')}
              class="calendar-more-due-flag size-[1em]"
            />
            <TaskDueFlag
              overdue
              label={t('calendar.moreIncludesOverdueTasks')}
              class="calendar-more-overdue-flag size-[1em]"
            />
          </span>
        )}
      </FullCalendar.MoreLinkContent>

      <FullCalendar.NowIndicatorContent>
        {(renderProps) => {
          if (renderProps.isAxis) return null;
          // Subscribe to FullCalendar's now-indicator render pass (`date` on
          // the line segment is the column's midnight, not the clock instant).
          void renderProps.date;
          return (
            <CurrentTimeAxisIndicator
              date={new Date()}
              timeFormat={props.settings.timeFormat}
              timeZone={timeZone()}
            />
          );
        }}
      </FullCalendar.NowIndicatorContent>

      <CalendarGridHost
        selectionColor={props.selection.color}
        initialScrollTop={props.initialScrollTop}
        eventElements={eventElements}
        chipMounts={chipMounts}
        onPress={interaction.press}
        lockOf={timeLockOf}
        children={props.children}
      />
    </FullCalendar.Root>
  );
}
