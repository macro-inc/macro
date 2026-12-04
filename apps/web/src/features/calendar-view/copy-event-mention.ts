import { getPreferredCalendarPeriodView } from '@app/features/calendar/calendar-preferences';
import type { CalendarEvent } from '@app/features/calendar/types';
import {
  calendarFocusedEventSearchKey,
  calendarPath,
} from '@app/features/calendar-view/calendar-url';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { writeClipboardData } from '@core/util/dataTransfer';
import { getWebOrigin } from '@core/util/webOrigin';

/** What a copied event needs to come back as a mention or a deep link. */
export type CalendarMentionTarget = {
  eventId: string;
  title: string;
  /** Pins one instance of a recurring series; absent for a series mention. */
  occurrenceKey?: string;
};

function isRecurring(event: CalendarEvent): boolean {
  return event.recurrenceLines.length > 0 || event.recurrenceId !== undefined;
}

/**
 * The same span shape `DocumentMentionNode.exportDOM` copies, so pasting
 * into any Macro editor reconstructs a live calendar mention through
 * `importDOM`. A series mention names the whole event; an instance of a
 * recurring event pins its occurrence key.
 */
function mentionHtml(target: CalendarMentionTarget): string {
  const span = document.createElement('span');
  span.setAttribute('data-document-mention', 'true');
  span.setAttribute('data-document-id', target.eventId);
  span.setAttribute('data-document-name', target.title);
  span.setAttribute('data-block-name', 'calendar');
  if (target.occurrenceKey) {
    span.setAttribute(
      'data-block-params',
      JSON.stringify({ occurrenceKey: target.occurrenceKey })
    );
  }
  span.textContent = target.title;
  return span.outerHTML;
}

/** Deep link to one event on the singleton Calendar view. */
export function calendarEventDeepLink(target: {
  eventId: string;
  occurrenceKey?: string;
}): string {
  const params = new URLSearchParams({
    [calendarFocusedEventSearchKey()]: target.eventId,
  });
  const path = calendarPath(getPreferredCalendarPeriodView());
  return `${getWebOrigin()}/app${path}?${params.toString()}`;
}

/**
 * Copy an event to the clipboard as a calendar mention (rich flavor) with a
 * deep link fallback (plain flavor). Must be called from a user gesture.
 */
export async function copyCalendarEventMentionTarget(
  target: CalendarMentionTarget,
  options: { silent?: boolean } = {}
) {
  const written = await writeClipboardData({
    'text/html': mentionHtml(target),
    'text/plain': calendarEventDeepLink(target),
  });
  if (written) {
    if (!options.silent) toast.success(t('calendar.copiedEvent'));
  } else {
    toast.failure(t('calendar.copyEventFailed'));
  }
  return written;
}

/**
 * Copy a calendar-grid event, pinning the instance when it repeats, from the
 * event panel's Copy event button, which confirms success in place.
 */
export async function copyCalendarEventMention(event: CalendarEvent) {
  if (event.teamProjection) return false;
  return copyCalendarEventMentionTarget(
    {
      eventId: event.eventId,
      title: event.title,
      occurrenceKey: isRecurring(event) ? event.occurrenceKey : undefined,
    },
    { silent: true }
  );
}
