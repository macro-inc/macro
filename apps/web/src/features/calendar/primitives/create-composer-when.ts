import type { DateTimeRangeProps } from '@app/components/date-time-range/date-time-range-context';
import {
  dayTimeOptions,
  endTimeOptions,
  formatDuration,
  splitLocalDateTime,
  type TimeOption,
  withinEndTimeWindow,
  withLocalTime,
} from '@app/components/date-time-range/time-options';
import { beginInteraction } from '@app/observability/flow';
import { formatLocalDate, parseLocalDate } from '@core/util/local-date';
import { differenceInCalendarDays } from 'date-fns';
import { createStore } from 'solid-js/store';
import type { PhoneMenuId } from './phone-menu-pattern';

export type WhenPicker =
  | 'when'
  | 'start-date'
  | 'end-date'
  | 'start-time'
  | 'end-time'
  | PhoneMenuId;

/** One owner for menu exclusion and range edits in both When compositions. */
export function createComposerWhen(options: {
  range: DateTimeRangeProps;
  setRange: (start: string, end: string) => void;
  setAllDay: (value: boolean) => void;
  detailsRevision?: () => number;
}) {
  const [state, setState] = createStore<{
    active?: WhenPicker;
    timedClock?: { start: string; end: string; revision?: number };
  }>({});
  let cleanup: (() => void) | undefined;
  const close = (picker?: WhenPicker) => {
    if (picker && picker !== state.active) return;
    const previous = cleanup;
    cleanup = undefined;
    setState('active', undefined);
    previous?.();
  };
  const open = (picker: WhenPicker, onClose?: () => void) => {
    if (state.active === picker) return;
    const interaction = beginInteraction('calendar.composer.when.open');
    try {
      const previous = cleanup;
      cleanup = onClose;
      previous?.();
      setState('active', picker);
    } finally {
      interaction.end();
    }
  };
  const toggle = (picker: WhenPicker) =>
    state.active === picker ? close() : open(picker);
  const start = (value: string) => {
    if (options.range.startDisabled) return;
    const range = options.range;
    const invalid = range.allDay ? value > range.end : value >= range.end;
    if (range.endDisabled) {
      if (!invalid) options.setRange(value, range.end);
      return;
    }
    range.onStartChange(value);
  };
  const end = (value: string) => {
    const range = options.range;
    if (range.endDisabled) return;
    range.onEndChange(value);
  };
  const range = (start: string, end: string) => {
    if (options.range.startDisabled || options.range.endDisabled || end < start)
      return;
    options.setRange(start, end);
  };
  const chooseDate = (endpoint: 'start' | 'end', date: Date) => {
    const range = options.range;
    const current = endpoint === 'start' ? range.start : range.end;
    const day = formatLocalDate(date);
    const value = range.allDay
      ? day
      : withLocalTime(day, splitLocalDateTime(current).time);
    if (endpoint === 'start') start(value);
    else end(value);
  };
  const timeOptions = (endpoint: 'start' | 'end'): TimeOption[] => {
    const range = options.range;
    if (endpoint === 'start') return dayTimeOptions(range.timeFormat);
    const from = splitLocalDateTime(range.start);
    const to = splitLocalDateTime(range.end);
    const fromDate = parseLocalDate(from.date);
    const toDate = parseLocalDate(to.date);
    if (!fromDate || !toDate) return [];
    const days = differenceInCalendarDays(toDate, fromDate);
    if (withinEndTimeWindow(range.start, range.end))
      return endTimeOptions(from.time, range.timeFormat);
    const startMinutes =
      Number(from.time.slice(0, 2)) * 60 + Number(from.time.slice(3));
    return dayTimeOptions(range.timeFormat).flatMap((option) => {
      const minutes =
        days * 1440 +
        Number(option.value.slice(0, 2)) * 60 +
        Number(option.value.slice(3)) -
        startMinutes;
      return minutes > 0
        ? [
            {
              ...option,
              dayOffset: days,
              id: `${days}|${option.value}`,
              detail: formatDuration(minutes),
            },
          ]
        : [];
    });
  };
  const chooseTime = (endpoint: 'start' | 'end', option: TimeOption) => {
    const interaction = beginInteraction('calendar.composer.time.select');
    try {
      const range = options.range;
      if (endpoint === 'start') start(withLocalTime(range.start, option.value));
      else {
        const date = parseLocalDate(range.start.slice(0, 10));
        if (!date) return;
        date.setDate(date.getDate() + option.dayOffset);
        end(withLocalTime(formatLocalDate(date), option.value));
      }
    } finally {
      interaction.end();
    }
  };
  const allDay = (value: boolean) => {
    close();
    if (options.range.allDay === value) return;
    if (value)
      setState('timedClock', {
        start: splitLocalDateTime(options.range.start).time,
        end: splitLocalDateTime(options.range.end).time,
        revision: options.detailsRevision?.(),
      });
    options.setAllDay(value);
    const clock = state.timedClock;
    if (value || !clock || clock.revision !== options.detailsRevision?.())
      return;
    const start = withLocalTime(options.range.start, clock.start);
    const end = withLocalTime(options.range.end, clock.end);
    // A shortened all-day range cannot restore a reversed overnight clock pair.
    if (end > start) options.setRange(start, end);
  };
  return {
    state,
    close,
    open,
    toggle,
    start,
    end,
    range,
    chooseDate,
    timeOptions,
    chooseTime,
    allDay,
  };
}
export type ComposerWhenModel = ReturnType<typeof createComposerWhen>;
