import type { CalendarGridTaskDrops } from '@app/features/calendar/components/CalendarGrid';
import {
  CalendarPageRenderer,
  type CalendarPageRenderHandle,
} from '@app/features/calendar/components/CalendarPageRenderer';
import type { CalendarPageBindings } from '@app/features/calendar/components/CalendarPagerContext';
import {
  type CalendarPageId,
  useCalendarPager,
} from '@app/features/calendar/components/CalendarPagerContext';
import {
  selectionOnPage,
  useCalendarView,
} from '@app/features/calendar/components/CalendarViewContext';
import { calendarSelectionToEditorInitialValues } from '@app/features/calendar/components/composer/event-form-model';
import { useCalendarComposerHost } from '@app/features/calendar/context/calendar-composer-host-context';
import {
  COMPOSER_PREVIEW_ID,
  projectComposerPreview,
} from '@app/features/calendar/core/composer-preview';
import type { DayDraftRangeBinding } from '@app/features/calendar/core/day-draft';
import { phoneSlotRange } from '@app/features/calendar/core/phone-slot';
import {
  type CalendarOccurrenceData,
  useCalendarOccurrenceData,
} from '@app/features/calendar/hooks/use-calendar-occurrence-data';
import type { CalendarTaskSelection } from '@app/features/calendar/hooks/use-calendar-task-flags';
import { useCalendarTaskFlags } from '@app/features/calendar/hooks/use-calendar-task-flags';
import { useCalendarTimeGridHoverIndicator } from '@app/features/calendar/hooks/use-calendar-time-grid-hover-indicator';
import { useCalendarSessionsFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import { useCreatingEventIds } from '@app/features/calendar/hooks/use-creating-event-ids';
import {
  teamOooSourceOwnerId,
  useTeamOooEvents,
} from '@app/features/calendar/hooks/use-team-ooo';
import { createDayDraftRange } from '@app/features/calendar/primitives/create-day-draft-range';
import {
  type CalendarEvent,
  DEFAULT_CALENDAR_SOURCE,
} from '@app/features/calendar/types';
import {
  clipCalendarDisplayRange,
  isCalendarRangeSupported,
} from '@app/features/calendar/utils/calendar-supported-range';
import type { CalendarTaskItem } from '@app/features/calendar/utils/calendar-task-entity';
import { guestEditsRestrictedMessage } from '@app/features/calendar/utils/event-guest-editing';
import {
  type CalendarEventTimeChange,
  calendarEventTimeFromFullCalendar,
  canEditCalendarEventTime,
} from '@app/features/calendar/utils/event-interaction';
import { consumeSuppressedCalendarDateSelection } from '@app/features/calendar/utils/open-event-outside-press';
import {
  scrollEventChipIntoView,
  timeGridScroller,
} from '@app/features/calendar/utils/time-grid-scroller';
import { mergeCalendarOverlays } from '@app/features/calendar-team/core/merge';
import { useOpenEventComposer } from '@app/features/calendar-view/components/use-open-event-composer';
import { TimeTrackingProvider } from '@app/features/time-tracking/time-tracking-provider';
import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { toast } from '@core/component/Toast/Toast';
import { ScrollIndicators } from '@core/component/VerticalScrollIndicators';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import type { DateSelectArg } from '@fullcalendar/core';
import type { DateClickArg } from '@fullcalendar/interaction';
import { useVisibleCalendarsQuery } from '@queries/calendar/calendars';
import {
  onCalendarEventCreated,
  onCalendarOccurrenceMoved,
} from '@queries/calendar/graphql/mutations';
import {
  isCalendarEventGone,
  isGuestEditRefused,
  useUpdateCalendarEventMutation,
} from '@queries/calendar/mutations';
import { createCalendarOccurrenceQueryRange } from '@queries/calendar/occurrences';
import { Button } from '@ui';
import { parseISO } from 'date-fns';
import {
  type Accessor,
  createDeferred,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  onMount,
  Show,
  untrack,
} from 'solid-js';
import { Portal } from 'solid-js/web';
import {
  calendarFocusTargetId,
  useCalendarFocus,
} from '../calendar-focus-target';
import { useCalendarOpening } from '../calendar-opening';
import { CalendarPeriodSkeleton } from '../calendar-view-skeleton';
import { TaskDueDetails } from '../task-due-details';
import {
  CalendarSessions,
  type CalendarSessionsHandle,
} from '../views/calendar-sessions';
import { PhoneMonthBars } from '../views/mobile/month-bars';
import { useCalendarTaskMembership } from '../views/shared/sidebar-tasks-context';
import { CalendarTaskDrops } from '../views/task-drops';
import { CalendarLoadingSkeleton } from './CalendarLoadingSkeleton';

interface CalendarScrollTarget {
  scrollElement: HTMLElement;
  fadeContainer: HTMLElement;
}

function CalendarScrollIndicators(props: {
  calendarElement: Accessor<HTMLElement | undefined>;
}) {
  const [target, setTarget] = createSignal<CalendarScrollTarget>();

  createEffect(
    on(props.calendarElement, (element) => {
      if (!element) {
        setTarget(undefined);
        return;
      }

      let updateFrame: number | undefined;
      const updateScrollElements = () => {
        const scrollElement = timeGridScroller(element);
        const fadeContainer = scrollElement?.parentElement;
        setTarget((current) => {
          if (!scrollElement || !fadeContainer) return undefined;
          return current?.scrollElement === scrollElement &&
            current.fadeContainer === fadeContainer
            ? current
            : { scrollElement, fadeContainer };
        });
      };
      const scheduleScrollElementUpdate = () => {
        if (updateFrame !== undefined) cancelAnimationFrame(updateFrame);
        updateFrame = requestAnimationFrame(() => {
          updateFrame = undefined;
          updateScrollElements();
        });
      };

      const mutationObserver = new MutationObserver(
        scheduleScrollElementUpdate
      );
      mutationObserver.observe(element, { childList: true, subtree: true });
      scheduleScrollElementUpdate();

      onCleanup(() => {
        mutationObserver.disconnect();
        if (updateFrame !== undefined) cancelAnimationFrame(updateFrame);
      });
    })
  );

  return (
    <Show keyed when={target()}>
      {(scrollTarget) => (
        <Portal
          mount={scrollTarget.fadeContainer}
          ref={(container) => {
            container.style.display = 'contents';
          }}
        >
          <ScrollIndicators
            scrollRef={() => scrollTarget.scrollElement}
            appearance="gradient"
            class="h-6"
          />
        </Portal>
      )}
    </Show>
  );
}

function CalendarPageDataStatus(props: {
  data: CalendarOccurrenceData;
  grid: CalendarPageRenderHandle;
  onLoadingBlockingChange: (blocking: boolean) => void;
}) {
  const isRangeUnavailable = createMemo(() => {
    const range = props.data.range();
    return range !== undefined && !isCalendarRangeSupported(range);
  });

  const showLoading = () =>
    !isRangeUnavailable() &&
    !props.data.occurrencesQuery.isError &&
    props.data.isLoading();

  return (
    <>
      <CalendarLoadingSkeleton
        element={props.grid.element()}
        dateInfo={props.grid.dateInfo()}
        loading={showLoading()}
        disabled={
          isRangeUnavailable() ||
          props.data.occurrencesQuery.isError ||
          (isMobile() && props.grid.dateInfo()?.view.type === 'dayGridMonth')
        }
        onBlockingChange={props.onLoadingBlockingChange}
      />
      <Show
        when={
          !isRangeUnavailable() &&
          props.data.occurrencesQuery.isError &&
          props.grid.element()
        }
      >
        {(element) => (
          <Portal mount={element()}>
            <div
              class="absolute inset-0 z-20 flex items-center justify-center rounded-xl bg-surface/90 p-6 text-center"
              aria-live="polite"
            >
              <div class="flex max-w-sm flex-col items-center gap-3">
                <div class="text-sm font-semibold text-ink">
                  Calendar unavailable
                </div>
                <p class="text-xs text-ink-muted">
                  We couldn’t load your calendar events. Try again.
                </p>
                <Button
                  aria-label="Retry loading calendar"
                  tooltip="Retry loading calendar"
                  variant="primary"
                  size="sm"
                  onClick={() =>
                    fireAndForget(
                      props.data.occurrencesQuery.refetch(),
                      'calendar-view'
                    )
                  }
                >
                  Retry
                </Button>
              </div>
            </div>
          </Portal>
        )}
      </Show>
    </>
  );
}

/** One persistent range owner; only its settled active page is interactive. */
export function Page(props: {
  id: CalendarPageId;
  initialDate: Date;
  useNarrowDayHeaders: boolean;
}) {
  const stage = useCalendarOpening();
  const pager = useCalendarPager();
  const calendarFocus = useCalendarFocus();
  const calendarView = useCalendarView();
  const composerHost = useCalendarComposerHost();
  const [loadingDecorationBlocking, setLoadingDecorationBlocking] =
    createSignal(false);
  const openEventComposer = useOpenEventComposer();
  const calendarsQuery = useVisibleCalendarsQuery();
  const firstWritableCalendar = createMemo(() =>
    calendarsQuery.isSuccess
      ? calendarsQuery.data?.find((calendar) => calendar.isWritable)
      : undefined
  );
  const range = createMemo(
    () => {
      const planned = pager.pageRange(props.id);
      const clipped =
        isMobile() && pager.periodView() === 'dayGridMonth'
          ? clipCalendarDisplayRange(planned.start, planned.end)
          : undefined;
      return createCalendarOccurrenceQueryRange(
        clipped?.start ?? planned.start,
        clipped?.end ?? planned.end
      );
    },
    undefined,
    {
      equals: (previous, next) =>
        previous.start === next.start &&
        previous.end === next.end &&
        previous.startDate === next.startDate &&
        previous.endDate === next.endDate,
    }
  );
  const [selectionColor, setSelectionColor] = createSignal<string>();
  const [dayDraft, setDayDraft] = createSignal<DayDraftRangeBinding>();
  let requestDayDraftClose: (() => void) | undefined;
  onCleanup(() => dayDraft()?.dispose());
  // The calendar's color as every surface shows it: the person's own first.
  const calendarColor = (calendarId: string | undefined) =>
    (calendarId && calendarView.sourceById().get(calendarId)?.color) ||
    DEFAULT_CALENDAR_SOURCE.color;
  const effectiveSelectionColor = () =>
    selectionColor() ?? calendarColor(firstWritableCalendar()?.id);
  const isActive = () => pager.isActive(props.id);
  const isInteractive = () =>
    isActive() &&
    pager.pager.phase() === 'idle' &&
    !data.isLoading() &&
    !data.occurrencesQuery.isError &&
    grid.api() !== undefined;
  const isPhoneMonth = () =>
    isMobile() && pager.periodView() === 'dayGridMonth';
  const dateInfo = createMemo(() => pager.pageDateInfo(props.id));
  const [pageElement, setPageElement] = createSignal<HTMLDivElement>();
  const [renderedGrid, setRenderedGrid] =
    createSignal<CalendarPageRenderHandle>();
  const emptyElements = new Map<string, HTMLElement>();
  const grid: CalendarPageRenderHandle = {
    element: () => renderedGrid()?.element() ?? pageElement(),
    api: () => renderedGrid()?.api(),
    dateInfo,
    get eventElements() {
      return renderedGrid()?.eventElements ?? emptyElements;
    },
    chipMounts: () => {
      renderedGrid()?.chipMounts();
      return undefined;
    },
  };
  const useNarrowWeekdayHeaders = () =>
    !isMobile() && props.useNarrowDayHeaders;
  // Let the checkbox update before remapping occurrences and redrawing the grid.
  const renderedHiddenSourceIds = createDeferred(calendarView.hiddenSourceIds);
  const renderedTeamMemberIds = createDeferred(calendarView.teamOooMemberIds);
  const isRenderedSourceVisible = (sourceId: string) => {
    const owner = teamOooSourceOwnerId(sourceId);
    if (owner !== undefined) return renderedTeamMemberIds().has(owner);
    return !renderedHiddenSourceIds().has(sourceId);
  };
  const data = useCalendarOccurrenceData({
    range,
    sourceById: calendarView.sourceById,
    sourcesReady: calendarView.sourcesReady,
    isSourceVisible: isRenderedSourceVisible,
    queryOptions: () => ({
      pollWhileSyncing: isActive(),
      refetchOnWindowFocus: isActive(),
    }),
  });
  const teamOoo = useTeamOooEvents({
    range,
    isSourceVisible: isRenderedSourceVisible,
    refetchOnWindowFocus: isActive,
  });
  const taskMembership = useCalendarTaskMembership();
  // A slot can change dates during momentum; only its current range owns rows.
  const taskFlags = useCalendarTaskFlags({
    range: () => {
      const current = range();
      return {
        start: parseISO(current.startDate),
        end: parseISO(current.endDate),
      };
    },
    surface: () => (isPhoneMonth() ? 'month' : 'grid'),
    isActive,
    extraTaskIds: taskMembership?.extraTaskIds,
    onOpen: () => {
      calendarView.closeEventDetails();
      sessions()?.closeDetails();
    },
  });
  const sessionsEnabled = useCalendarSessionsFlag();
  const [sessions, setSessions] = createSignal<CalendarSessionsHandle>();
  createEffect(
    on(
      () =>
        [
          isActive(),
          calendarView.selectedEventKey(),
          sessions()?.binding.selectedBlockId,
        ] as const,
      ([active, event, session]) => {
        if (!active || event || session) taskFlags.close();
      }
    )
  );
  const [taskDrops, setTaskDrops] = createSignal<CalendarGridTaskDrops>();
  const sourceEvents = createMemo(() =>
    mergeCalendarOverlays(data.visibleEvents(), teamOoo.events())
  );
  const sourceEventsById = createMemo(
    () => new Map(sourceEvents().map((event) => [event.id, event]))
  );
  const visibleEvents = createMemo(() =>
    projectComposerPreview(
      sourceEvents(),
      dayDraft()?.range() ? undefined : composerHost?.preview(),
      composerHost?.previewEvent()
    )
  );
  const eventsById = createMemo(
    () => new Map(visibleEvents().map((event) => [event.id, event]))
  );
  const creatingEventIds = useCreatingEventIds(visibleEvents);
  // Details opened on a new event show the server's copy before the grid
  // draws it, so its chip stays the selected one until then. Every chip reads
  // it, so it is worked out once per change.
  const selectedChipId = createMemo(() => {
    const selected = calendarView.selectedEvent();
    if (!selected) return undefined;
    return (selectionOnPage(selected, eventsById()) ?? selected).id;
  });
  createEffect(
    on(
      () => composerHost?.preview(),
      (preview) => {
        if (!preview || !isActive()) return;
        // Replace the original native selection; only the current draft paints.
        grid.api()?.unselect();
        const frame = requestAnimationFrame(() => {
          const element = grid.eventElements.get(
            composerHost?.previewEvent()?.id ?? COMPOSER_PREVIEW_ID
          );
          if (element) scrollEventChipIntoView(grid.element(), element);
        });
        onCleanup(() => cancelAnimationFrame(frame));
      }
    )
  );
  const updateEventTime = useUpdateCalendarEventMutation();
  let selectionCleanup: (() => void) | undefined;
  const claimSelectionCleanup = (clear: () => void) => {
    const cleanup = pager.claimGridSelection(clear);
    selectionCleanup = cleanup;
    return cleanup;
  };
  const releaseSelection = (cleanup: () => void) => {
    cleanup();
    if (selectionCleanup !== cleanup) return;
    selectionCleanup = undefined;
    setSelectionColor(undefined);
  };
  const handleDateClick = (selection: DateClickArg) => {
    if (!isInteractive() || pager.periodView() !== 'timeGridDay') return;
    if (dayDraft()) {
      requestDayDraftClose?.();
      return;
    }
    if (consumeSuppressedCalendarDateSelection()) return;
    const interaction = beginInteraction('calendar.slot.create');
    const calendar = firstWritableCalendar();
    const range = phoneSlotRange(selection.date, selection.allDay);
    const cleanup = claimSelectionCleanup(() =>
      selection.view.calendar.unselect()
    );
    try {
      const draft = selection.allDay ? undefined : createDayDraftRange(range);
      if (draft) setDayDraft(draft);
      else selection.view.calendar.select(range);
      // Keep the selected slot above the low sheet after its layout settles.
      const scrollFrame = requestAnimationFrame(() => {
        if (isActive())
          selection.view.calendar.scrollToTime({
            hours: Math.max(0, range.start.getHours() - 3),
          });
      });
      setSelectionColor(calendarColor(calendar?.id));
      const handle = openEventComposer({
        useConferencePreference: true,
        initialDrawerHeight: 42,
        dayDraftRange: draft,
        initialValues: {
          ...calendarSelectionToEditorInitialValues(range, true),
          ...(calendar ? { calendarId: calendar.id } : {}),
        },
        onCalendarChange: (_calendarId, color) => {
          if (selectionCleanup === cleanup) setSelectionColor(color);
        },
        onClose: () => {
          cancelAnimationFrame(scrollFrame);
          releaseSelection(cleanup);
          draft?.dispose();
          if (dayDraft() === draft) {
            setDayDraft(undefined);
            requestDayDraftClose = undefined;
          }
        },
      });
      requestDayDraftClose = handle?.close;
    } finally {
      interaction.end();
    }
  };
  const handleSelect = (selection: DateSelectArg) => {
    if (!isInteractive()) return;
    // The press that closes open event details also hits the grid. FullCalendar
    // selects on mouseup, after the details have already closed, so that
    // gesture must not open a new event.
    if (consumeSuppressedCalendarDateSelection()) {
      selection.view.calendar.unselect();
      return;
    }
    const calendar = firstWritableCalendar();
    const gridElement = pager.activePage()?.element();
    const cleanup = claimSelectionCleanup(() =>
      selection.view.calendar.unselect()
    );
    setSelectionColor(calendarColor(calendar?.id));
    openEventComposer({
      useConferencePreference: true,
      anchorRect: () => {
        if (!isActive() || !gridElement?.isConnected) return undefined;
        return gridElement
          .querySelector<HTMLElement>('.fc-highlight')
          ?.getBoundingClientRect();
      },
      returnFocus: gridElement,
      initialValues: {
        ...calendarSelectionToEditorInitialValues(selection, true),
        ...(calendar ? { calendarId: calendar.id } : {}),
      },
      onCalendarChange: (_calendarId: string, color: string) => {
        if (selectionCleanup === cleanup) setSelectionColor(color);
      },
      onClose: () => releaseSelection(cleanup),
    });
  };

  const handleEventTimeChange = (
    change: CalendarEventTimeChange,
    event: CalendarEvent | undefined
  ) => {
    if (
      !isInteractive() ||
      updateEventTime.isPending ||
      !event ||
      !canEditCalendarEventTime(event)
    ) {
      change.revert();
      return;
    }

    const time = calendarEventTimeFromFullCalendar(change.event, event);
    if (!time) {
      change.revert();
      return;
    }

    updateEventTime.mutate(
      { eventId: event.eventId, calendarId: event.calendarId, patch: { time } },
      {
        onError: (error) => {
          change.revert();
          if (isGuestEditRefused(error)) {
            toast.failure(guestEditsRestrictedMessage());
            return;
          }
          if (isCalendarEventGone(error)) {
            toast.failure(t('calendar.previewEventGone'));
            return;
          }
          toast.failure(t('calendar.updateEventFailed'), {
            subtext: error.message,
          });
        },
      }
    );
  };

  const bindings: CalendarPageBindings = {
    get events() {
      return visibleEvents();
    },
    get eventsById() {
      return eventsById();
    },
    get initialScrollTop() {
      return pager.scrollTop();
    },
    get dayDraft() {
      return dayDraft();
    },
    get composerPreviewId() {
      if (!composerHost?.preview()) return undefined;
      return dayDraft()?.range()
        ? undefined
        : (composerHost.previewEvent()?.id ?? COMPOSER_PREVIEW_ID);
    },
    taskDues: taskFlags.grid,
    get taskSessions() {
      return sessions()?.binding;
    },
    get taskDrops() {
      return taskDrops();
    },
    get settings() {
      return {
        initialView: pager.periodView(),
        showWeekends: calendarView.displaySettings.showWeekends,
        compactAllDaySlot: isMobile(),
        showTimedDueCheck: !isTouchDevice(),
        weekStartsOn: calendarView.displaySettings.weekStartsOn,
        timeFormat: calendarView.displaySettings.timeFormat,
        useNarrowDayHeaders: useNarrowWeekdayHeaders(),
        useNarrowEventContent: props.useNarrowDayHeaders,
      };
    },
    selection: {
      get color() {
        return effectiveSelectionColor();
      },
      get eventId() {
        return isActive() ? selectedChipId() : undefined;
      },
      get onDateSelect() {
        return isMobile() ? undefined : handleSelect;
      },
      get onDateClick() {
        return isMobile() ? handleDateClick : undefined;
      },
      onEventSelect: (
        event: CalendarEvent,
        element: HTMLElement,
        keyboard?: boolean
      ) => {
        if (!isInteractive()) return;
        if (dayDraft()) {
          requestDayDraftClose?.();
          return;
        }
        sessions()?.closeDetails();
        calendarView.selectEvent(
          event,
          element,
          'grid',
          keyboard ? { focus: true } : undefined
        );
      },
      onSelectedEventMount: (event: CalendarEvent, element: HTMLElement) => {
        if (
          composerHost?.preview() &&
          event.id === composerHost.previewEvent()?.id
        )
          return;
        if (isInteractive()) calendarView.reanchorSelectedEvent(event, element);
      },
    },
    get eventTimeChangePending() {
      return updateEventTime.isPending;
    },
    get immovableEventIds() {
      return creatingEventIds();
    },
    onEventTimeChange: handleEventTimeChange,
    onEventInteractionChange: (active) => {
      if (!active || isActive()) pager.setPagingLocked(active);
    },
  };

  return (
    <div
      ref={setPageElement}
      class="relative size-full min-w-0 min-h-0"
      classList={{
        'phone-month-page': isMobile() && pager.periodView() === 'dayGridMonth',
        'phone-time-page': isMobile() && pager.periodView() !== 'dayGridMonth',
      }}
      aria-busy={data.isLoading() || loadingDecorationBlocking()}
    >
      <Show
        when={!isPhoneMonth()}
        fallback={
          <PhoneMonthBars
            range={dateInfo()}
            initialDate={props.initialDate}
            events={visibleEvents()}
            tasks={taskFlags}
            loading={!data.occurrencesQuery.isError && data.isLoading()}
            timeFormat={calendarView.displaySettings.timeFormat}
            showWeekends={calendarView.displaySettings.showWeekends}
            weekStartsOn={calendarView.displaySettings.weekStartsOn}
            focusTarget={isActive() ? calendarFocus.pendingTarget() : undefined}
            onFocusHandled={(requestId) => calendarFocus.consume(requestId)}
            onSelect={(event, element, keyboard) => {
              if (
                composerHost?.preview() &&
                event.id ===
                  (composerHost.previewEvent()?.id ?? COMPOSER_PREVIEW_ID)
              )
                return;
              if (isActive()) {
                calendarView.selectEvent(
                  event,
                  element,
                  'grid',
                  keyboard ? { focus: true } : undefined
                );
              }
            }}
          />
        }
      >
        <Show
          when={stage() === 'grid'}
          fallback={<CalendarPeriodSkeleton period={pager.periodView()} />}
        >
          <CalendarPageRenderer
            {...bindings}
            date={pager.pageDate(props.id)}
            dateInfo={dateInfo()}
            interactive={isInteractive()}
          >
            {(handle) => {
              setRenderedGrid(handle);
              onCleanup(() => setRenderedGrid(undefined));
              return null;
            }}
          </CalendarPageRenderer>
        </Show>
      </Show>
      <Show when={sessionsEnabled() && !isPhoneMonth()}>
        <TimeTrackingProvider>
          <CalendarSessions
            range={() => {
              const current = range();
              return {
                start: parseISO(current.startDate),
                end: parseISO(current.endDate),
              };
            }}
            isActive={isActive}
            surface="grid"
            timeFormat={() => calendarView.displaySettings.timeFormat}
            canSelect={() => {
              if (!isInteractive()) return false;
              if (!dayDraft()) return true;
              requestDayDraftClose?.();
              return false;
            }}
            onHandle={setSessions}
          />
        </TimeTrackingProvider>
        {/* Only the Tasks list on desktop drags a task onto the page in view. */}
        <Show when={!isMobile() && isActive()}>
          <CalendarTaskDrops
            timeFormat={calendarView.displaySettings.timeFormat}
            returnFocus={() => pager.activePage()?.element()}
            onHandle={setTaskDrops}
          />
        </Show>
      </Show>
      <Show when={isActive() && taskFlags.selected()}>
        {(initialSelection) => {
          const selection = createMemo(
            (last: CalendarTaskSelection) => taskFlags.selected() ?? last,
            untrack(initialSelection)
          );
          const task = createMemo(
            (last: CalendarTaskItem) => taskFlags.selectedTask() ?? last,
            selection().task
          );
          return (
            <TaskDueDetails
              selection={selection()}
              task={task()}
              surface={isPhoneMonth() ? 'month' : 'grid'}
              overdue={taskFlags.isOverdue(task())}
              onClose={taskFlags.close}
            />
          );
        }}
      </Show>
      <CalendarPageHost
        id={props.id}
        data={data}
        teamEvents={teamOoo.events}
        eventsById={sourceEventsById}
        grid={grid}
        onLoadingBlockingChange={setLoadingDecorationBlocking}
        scrollIndicators={!isMobile()}
        focusInOverlay={isPhoneMonth()}
      />
    </div>
  );
}

function CalendarPageHost(props: {
  id: CalendarPageId;
  data: CalendarOccurrenceData;
  /** Teammate out-of-office events rendered on this page. */
  teamEvents: Accessor<CalendarEvent[]>;
  /** Occurrence events merged with the team out-of-office overlay. */
  eventsById: Accessor<Map<string, CalendarEvent>>;
  grid: CalendarPageRenderHandle;
  onLoadingBlockingChange: (blocking: boolean) => void;
  focusInOverlay?: boolean;
  scrollIndicators: boolean;
}) {
  const pager = useCalendarPager();
  const calendarView = useCalendarView();
  const calendarFocus = useCalendarFocus();
  const isActive = () => pager.isActive(props.id);

  // A block navigation request pages this calendar instance to one occurrence
  // and opens its details once FullCalendar has mounted the target chip.
  let navigatedFor: number | undefined;
  createEffect(() => {
    props.grid.chipMounts();
    const target = calendarFocus.pendingTarget();
    if (!target || !isActive()) return;
    // Cached occurrences can resolve before onMount registers this page.
    // Wait reactively so a no-op navigation cannot consume the request.
    if (!props.focusInOverlay && !props.grid.api()) return;
    const dateInfo = props.grid.dateInfo();
    if (!dateInfo) return;
    if (
      !target.inPlace &&
      (target.date < dateInfo.start || target.date >= dateInfo.end)
    ) {
      // Navigate once per request; the effect re-runs as the destination
      // page's chips mount, and by then the date is inside the view.
      if (navigatedFor !== target.requestId) {
        navigatedFor = target.requestId;
        pager.navigateToDate(target.date);
      }
      return;
    }
    if (props.focusInOverlay) return;
    const targetId = calendarFocusTargetId(target);
    const event = props.eventsById().get(targetId);
    const chip = props.grid.eventElements.get(targetId);
    if (!event || !chip?.isConnected) return;
    calendarFocus.consume(target.requestId);
    scrollEventChipIntoView(props.grid.element(), chip);
    calendarView.selectEvent(
      event,
      chip,
      'grid',
      target.focus ? { focus: true } : undefined
    );
  });

  useCalendarTimeGridHoverIndicator(() =>
    isActive() && props.grid.api() ? props.grid.element() : undefined
  );

  onMount(() => {
    const unregister = pager.registerPage({
      id: props.id,
      api: props.grid.api,
      dateInfo: props.grid.dateInfo,
      element: props.grid.element,
      data: props.data,
      teamEvents: props.teamEvents,
    });
    onCleanup(unregister);
  });

  createEffect(
    on(isActive, (active, wasActive) => {
      if (
        active &&
        wasActive === false &&
        props.data.occurrencesQuery.isSuccess &&
        props.data.occurrencesQuery.isStale &&
        !props.data.occurrencesQuery.isFetching
      ) {
        fireAndForget(props.data.occurrencesQuery.refetch(), 'calendar-view');
      }
    })
  );

  // A create or a move can land after the page already shows the server's
  // copy.
  const [landings, setLandings] = createSignal(0);
  const landed = () => setLandings((count) => count + 1);
  onCleanup(onCalendarEventCreated(landed));
  onCleanup(onCalendarOccurrenceMoved(landed));
  // An absent event proves nothing until its occurrences and source metadata
  // are ready to render. An answer that only finishes a sync keeps the same
  // events, so the check follows this too.
  const rangeIsCurrent = () =>
    props.data.occurrencesQuery.isSuccess &&
    !props.data.occurrencesQuery.isPlaceholderData &&
    !props.data.isLoading() &&
    !props.data.isSyncing();
  createEffect(
    on(
      () =>
        [
          isActive(),
          calendarView.selectedEvent()?.id,
          props.eventsById(),
          rangeIsCurrent(),
          landings(),
        ] as const,
      ([active, selectedEventId, eventsById, current]) => {
        if (!active || !selectedEventId) return;

        calendarView.refreshSelectedEventFromPage(
          eventsById,
          current,
          (id) => props.grid.eventElements.get(id),
          props.grid.dateInfo()
        );
      }
    )
  );

  return (
    <>
      <Show when={props.scrollIndicators}>
        <CalendarScrollIndicators calendarElement={props.grid.element} />
      </Show>
      <CalendarPageDataStatus
        data={props.data}
        grid={props.grid}
        onLoadingBlockingChange={props.onLoadingBlockingChange}
      />
    </>
  );
}
