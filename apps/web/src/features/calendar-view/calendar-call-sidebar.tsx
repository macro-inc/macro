import { formatLocale, t } from '@app/lib/i18n';
import { useUserId } from '@core/context/user';
import { openExternalUrl } from '@core/util/url';
import { getWebOrigin } from '@core/util/webOrigin';
import { useNavigate } from '@solidjs/router';
import { addDays, isSameDay } from 'date-fns';
import { createDeferred, createMemo } from 'solid-js';
import {
  selectionOnPage,
  useCalendarView,
} from '../calendar/components/CalendarViewContext';
import type { CalendarTimeFormat } from '../calendar/types';
import { formatCompactCalendarTime } from '../calendar/utils/time-format';
import { calendarCallNavigation } from '../meetings/core/calendar-calls';
import type { UpcomingCalendarEvent } from '../meetings/core/upcoming-calendar-events';
import { createCallSidebarClock } from '../meetings/primitives/call-sidebar';
import { useActiveQuickCallsSource } from '../meetings/queries/active-quick-calls';
import { useUpcomingCalendarEventsSource } from '../meetings/queries/upcoming-calendar-events';
import { CallSidebar } from '../meetings/views/call-sidebar';

/**
 * When an upcoming event starts, as its row says it: "Now", a time today,
 * "Tomorrow · 3pm", or "Dec 9 · All day".
 */
export function upcomingEventWhen(
  call: UpcomingCalendarEvent,
  now: Date,
  timeFormat: CalendarTimeFormat
): string {
  const start = new Date(
    call.allDay ? `${call.start.slice(0, 10)}T00:00:00` : call.start
  );
  let day: string;
  if (isSameDay(start, now)) {
    day = t('calendar.today');
  } else if (isSameDay(start, addDays(now, 1))) {
    day = t('calendar.tomorrow');
  } else {
    day = new Intl.DateTimeFormat(formatLocale(), {
      month: 'short',
      day: 'numeric',
    }).format(start);
  }
  if (call.allDay) {
    return t('calendar.upcomingAllDay', { day });
  }
  if (start <= now) {
    return t('calendar.upcomingNow');
  }
  const time = formatCompactCalendarTime(start, timeFormat);
  if (isSameDay(start, now)) {
    return time;
  }
  return t('calendar.upcomingDayTime', { day, time });
}

/** Production wiring, mounted within the section's Suspense boundary. */
export function CalendarCallSidebar() {
  const calendar = useCalendarView();
  const userId = useUserId();
  const now = createCallSidebarClock();
  const renderedHiddenSourceIds = createDeferred(calendar.hiddenSourceIds);
  const isRenderedSourceVisible = (sourceId: string) =>
    !renderedHiddenSourceIds().has(sourceId);
  const upcoming = useUpcomingCalendarEventsSource({
    userId,
    sourceById: calendar.sourceById,
    sourcesReady: calendar.sourcesReady,
    isSourceVisible: isRenderedSourceVisible,
    now,
  });
  const active = useActiveQuickCallsSource(() => userId());
  const navigate = useNavigate();
  // Details opened on a new event show the server's copy before this list
  // redraws it, so its row stays the selected one until then.
  const selectedRowId = createMemo(() => {
    const selected = calendar.selectedEvent();
    if (!selected) return undefined;
    const rows = new Map(upcoming.events().map((row) => [row.id, row]));
    return (selectionOnPage(selected, rows) ?? selected).id;
  });

  const when = (call: UpcomingCalendarEvent) =>
    upcomingEventWhen(call, now(), calendar.displaySettings.timeFormat);

  return (
    <CallSidebar
      sources={{ upcoming, active }}
      now={now}
      when={when}
      selectedEventId={selectedRowId()}
      actions={{
        openEvent: (event, anchor, keyboard) => {
          const calendarEvent = upcoming.findEvent(event.id);
          if (calendarEvent) {
            calendar.selectEvent(
              calendarEvent,
              anchor,
              'agenda',
              keyboard ? { focus: true } : undefined
            );
          }
        },
        join: (url) => {
          const target = calendarCallNavigation(url, getWebOrigin());
          if (target.kind === 'internal') navigate(target.path);
          else openExternalUrl(target.url);
        },
      }}
    />
  );
}
