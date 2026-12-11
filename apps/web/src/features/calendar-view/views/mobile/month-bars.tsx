import { calendarSelectionToEditorInitialValues } from '@app/features/calendar/components/composer/event-form-model';
import { useCalendarNavigation } from '@app/features/calendar/context/calendar-navigation-context';
import {
  isTaskDayItem,
  taskDayItem,
} from '@app/features/calendar/core/calendar-task';
import type { CalendarPageDateInfo } from '@app/features/calendar/core/page-range';
import type { CalendarTaskFlags } from '@app/features/calendar/hooks/use-calendar-task-flags';
import { createLocalToday } from '@app/features/calendar/primitives/create-local-today';
import type {
  CalendarEvent,
  CalendarTimeFormat,
} from '@app/features/calendar/types';
import { getCalendarSupportedRange } from '@app/features/calendar/utils/calendar-supported-range';
import type { CalendarTaskItem } from '@app/features/calendar/utils/calendar-task-entity';
import { beginInteraction } from '@app/observability/flow';
import { formatLocalDate } from '@core/util/local-date';
import { createElementSize } from '@solid-primitives/resize-observer';
import { addDays } from 'date-fns';
import { batch, createEffect, createMemo, createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import {
  type CalendarFocusTarget,
  calendarFocusTargetId,
} from '../../calendar-focus-target';
import { CalendarLoadingSkeleton } from '../../components/CalendarLoadingSkeleton';
import {
  MonthDaySheet,
  type PhoneMonthItem,
} from '../../components/month/MonthDaySheet';
import { MonthGrid } from '../../components/month/MonthGrid';
import { useOpenEventComposer } from '../../components/use-open-event-composer';
import {
  layoutPhoneMonthWeek,
  phoneMonthBarCapacity,
  phoneMonthRange,
} from '../../core/phone-month-layout';
import { createPhoneMonth } from '../../primitives/create-phone-month';

export function PhoneMonthBars(props: {
  range: CalendarPageDateInfo | undefined;
  initialDate: Date;
  events: CalendarEvent[];
  tasks: CalendarTaskFlags;
  showWeekends: boolean;
  weekStartsOn: 0 | 1;
  timeFormat: CalendarTimeFormat;
  loading: boolean;
  focusTarget?: CalendarFocusTarget;
  onFocusHandled: (requestId: number) => void;
  onSelect: (
    event: CalendarEvent,
    element: HTMLElement,
    keyboard?: boolean
  ) => void;
}) {
  const navigation = useCalendarNavigation();
  const [card, setCard] = createSignal<HTMLDivElement>();
  const size = createElementSize(card);
  const openComposer = useOpenEventComposer();
  const [sheetState, setSheetState] = createStore<{
    open: boolean;
    ignoredFocus?: number;
  }>({ open: false });
  const setOpen = (open: boolean) => setSheetState('open', open);
  let handledFocus: number | undefined;
  const [sheet, setSheet] = createSignal<HTMLDivElement>();
  const today = createLocalToday();
  const currentMonth = () =>
    props.range?.view.currentStart ?? props.initialDate;
  const range = createMemo(() =>
    phoneMonthRange(currentMonth(), props.weekStartsOn)
  );
  // An absence drawn on this month that began before it opens on its first
  // day here, in the day sheet as in the effect that opens it.
  const focusDay = (target: CalendarFocusTarget) => {
    const start = range().start;
    return target.inPlace && target.date < start ? start : target.date;
  };
  const month = createPhoneMonth({
    start: () => range().start,
    month: currentMonth,
    initialDate: props.initialDate,
    dayCount: () => range().dayCount,
    events: (): PhoneMonthItem[] => [
      ...props.events,
      ...props.tasks.tasks().flatMap((task) => {
        const item = taskDayItem(task);
        return item ? [item] : [];
      }),
    ],
    showWeekends: () => props.showWeekends,
    focusDate: () => {
      const target = props.focusTarget;
      return !target || target.requestId === sheetState.ignoredFocus
        ? undefined
        : focusDay(target);
    },
  });
  const capacity = () => phoneMonthBarCapacity(size.height, range().weekCount);
  const weeks = createMemo(() => {
    const bounds = range();
    const columns = props.showWeekends ? 7 : 5;
    const days = month.days();
    return Array.from({ length: bounds.weekCount }, (_, index) => {
      const week = days.slice(index * columns, (index + 1) * columns);
      return layoutPhoneMonthWeek(week, capacity());
    });
  });
  const supported = getCalendarSupportedRange();
  const cancelPendingFocus = () => {
    const target = props.focusTarget;
    if (!target) return;
    const alreadyHandled = handledFocus === target.requestId;
    handledFocus = target.requestId;
    setSheetState('ignoredFocus', target.requestId);
    if (!alreadyHandled) props.onFocusHandled(target.requestId);
  };
  const changeSheetOpen = (open: boolean) => {
    if (!open) cancelPendingFocus();
    setOpen(open);
  };
  const dayButton = (date: Date) =>
    card()?.querySelector<HTMLElement>(
      `[data-date="${formatLocalDate(date)}"]`
    ) ?? undefined;
  // The sheet gives the day button the keyboard back only when it is
  // dismissed: what it hands over to (an event's details, the composer, a
  // task) has the keyboard by the time it finishes closing.
  let handedOver = false;
  const keepHandedOverFocus = (event: Event) => {
    if (handedOver) event.preventDefault();
  };
  const selectEvent = (
    event: CalendarEvent,
    element: HTMLElement,
    keyboard?: boolean
  ) => {
    // Closing the day sheet unmounts the tapped row; keep the connected day
    // button as anchor so closing the event drawer can return keyboard focus.
    const anchor = dayButton(month.selected()) ?? element;
    handedOver = true;
    batch(() => {
      cancelPendingFocus();
      setOpen(false);
      props.onSelect(event, anchor, keyboard);
    });
  };
  const openTask = (task: CalendarTaskItem) => {
    handedOver = true;
    batch(() => {
      cancelPendingFocus();
      setOpen(false);
    });
    props.tasks.open(task);
  };
  const openDaySheet = (date: Date) => {
    handedOver = false;
    month.pick(date);
    setOpen(true);
  };
  const pick = (date: Date) => {
    const interaction = beginInteraction('calendar.month.day.open');
    try {
      batch(() => {
        cancelPendingFocus();
        openDaySheet(date);
      });
    } finally {
      interaction.end();
    }
  };
  let navigatedFocus: string | undefined;
  createEffect(() => {
    const target = props.focusTarget;
    if (!target || target.requestId === handledFocus) return;
    const bounds = range();
    const date = focusDay(target);
    if (date < bounds.start || date >= bounds.end) {
      if (target.inPlace) return;
      const key = `${target.requestId}:${bounds.start.getTime()}`;
      if (navigatedFocus !== key) {
        navigatedFocus = key;
        setOpen(false);
        navigation.navigateToDate(target.date);
      }
      return;
    }
    openDaySheet(date);
    const root = sheet();
    const event = month
      .events()
      .find(
        (item): item is CalendarEvent =>
          !isTaskDayItem(item) && item.id === calendarFocusTargetId(target)
      );
    const row = Array.from(
      root?.querySelectorAll<HTMLElement>('[data-calendar-month-event]') ?? []
    ).find((element) => element.dataset.calendarMonthEvent === event?.id);
    if (!event || !row?.isConnected) return;
    handledFocus = target.requestId;
    row.scrollIntoView({ block: 'nearest' });
    selectEvent(event, row, target.focus);
    props.onFocusHandled(target.requestId);
  });
  const createOnDay = () => {
    const date = month.selected();
    handedOver = true;
    cancelPendingFocus();
    setOpen(false);
    const interaction = beginInteraction('calendar.month.create');
    try {
      openComposer({
        useConferencePreference: true,
        returnFocus: () => dayButton(date),
        initialValues: calendarSelectionToEditorInitialValues(
          { start: date, end: addDays(date, 1), allDay: true },
          true
        ),
      });
    } finally {
      interaction.end();
    }
  };
  return (
    <div class="phone-month absolute inset-0 z-10 flex min-h-0 flex-col">
      <MonthGrid
        weeks={weeks()}
        month={currentMonth()}
        today={today()}
        selected={sheetState.open ? month.selected() : undefined}
        capacity={capacity()}
        cardRef={setCard}
        isSupported={(date) => date >= supported.start && date < supported.end}
        onPick={pick}
      />
      <CalendarLoadingSkeleton
        element={card()}
        dateInfo={props.range}
        loading={props.loading}
        disabled={false}
      />
      <MonthDaySheet
        open={sheetState.open}
        date={month.selected()}
        events={month.events()}
        timeFormat={props.timeFormat}
        tasks={props.tasks}
        onOpenChange={changeSheetOpen}
        onFinalFocus={keepHandedOverFocus}
        onCreate={createOnDay}
        onSelect={selectEvent}
        onOpenTask={openTask}
        ref={setSheet}
      />
    </div>
  );
}
