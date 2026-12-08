import { usePending } from '@app/observability/flow';
import { useUserId } from '@core/context/user';
import {
  type CalendarOccurrenceQueryRange,
  type CalendarOccurrencesQueryOptions,
  useCalendarOccurrencesQuery,
} from '@queries/calendar/occurrences';
import { CalendarSyncStatus } from '@service-storage/generated/schemas/calendarSyncStatus';
import { type Accessor, createMemo, untrack } from 'solid-js';
import { keepUnchangedEvents } from '../core/keep-unchanged-events';
import {
  type CalendarEvent,
  type CalendarSource,
  isCalendarEventVisible,
  mapCalendarOccurrence,
} from '../types';
import { isCalendarRangeSupported } from '../utils/calendar-supported-range';

export interface CalendarOccurrenceData {
  range: Accessor<CalendarOccurrenceQueryRange | undefined>;
  occurrencesQuery: ReturnType<typeof useCalendarOccurrencesQuery>;
  events: Accessor<CalendarEvent[]>;
  visibleEvents: Accessor<CalendarEvent[]>;
  eventsById: Accessor<Map<string, CalendarEvent>>;
  isLoading: Accessor<boolean>;
  isSyncing: Accessor<boolean>;
}

export interface CalendarOccurrenceDataOptions {
  range: Accessor<CalendarOccurrenceQueryRange | undefined>;
  sourceById?: Accessor<ReadonlyMap<string, CalendarSource>>;
  /** Wait for calendar metadata before painting source colors. */
  sourcesReady?: Accessor<boolean>;
  isSourceVisible?: (sourceId: string) => boolean;
  queryOptions?: Accessor<CalendarOccurrencesQueryOptions>;
}

/** Query-backed occurrence data shared by calendar rendering surfaces. */
export function useCalendarOccurrenceData(
  options: CalendarOccurrenceDataOptions
): CalendarOccurrenceData {
  const userId = useUserId();
  const isRangeSupported = createMemo(() => {
    const range = options.range();
    return range !== undefined && isCalendarRangeSupported(range);
  });
  const occurrencesQuery = useCalendarOccurrencesQuery(
    () => ({ userId: userId(), range: options.range() }),
    () => {
      const queryOptions = options.queryOptions?.();
      return {
        ...queryOptions,
        enabled: isRangeSupported() && queryOptions?.enabled !== false,
      };
    }
  );
  const events = createMemo<CalendarEvent[]>((previous) => {
    const hasSettled = occurrencesQuery.isSuccess || occurrencesQuery.isError;
    if (
      !isRangeSupported() ||
      !hasSettled ||
      occurrencesQuery.isPlaceholderData ||
      options.sourcesReady?.() === false
    )
      return [];
    // A failed background refresh still owns the same account/range cache.
    // Initial failures and another query's placeholder data cannot supply rows.
    const data = occurrencesQuery.data;
    if (!data) return [];
    const sourceById = options.sourceById?.();
    const next = data.items.map((item) =>
      mapCalendarOccurrence(item, {
        sourceById,
        isSourceVisible: options.isSourceVisible,
      })
    );
    // The reads above already track every answer; the comparison walks both.
    return untrack(() => keepUnchangedEvents(previous, next));
  }, []);
  const visibleEvents = createMemo(() =>
    events().filter((event) =>
      isCalendarEventVisible(event, options.isSourceVisible)
    )
  );
  const eventsById = createMemo(
    () => new Map(events().map((event) => [event.id, event]))
  );
  const isLoading = () =>
    options.range() === undefined ||
    (isRangeSupported() &&
      (occurrencesQuery.isPending || options.sourcesReady?.() === false));
  const isSyncing = () =>
    occurrencesQuery.isSuccess &&
    occurrencesQuery.data?.syncStatus === CalendarSyncStatus.syncing;

  usePending(
    'calendar.occurrences',
    () =>
      isRangeSupported() &&
      (occurrencesQuery.isLoading ||
        (occurrencesQuery.isSuccess && options.sourcesReady?.() === false))
  );
  return {
    range: options.range,
    occurrencesQuery,
    events,
    visibleEvents,
    eventsById,
    isLoading,
    isSyncing,
  };
}
