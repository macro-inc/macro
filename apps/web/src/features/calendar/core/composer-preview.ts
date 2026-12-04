import {
  type CalendarEvent,
  type CalendarSource,
  DEFAULT_CALENDAR_SOURCE,
  DEFAULT_GUEST_POLICY,
  NO_VIEWER_CAPABILITIES,
} from '../types';

export const COMPOSER_PREVIEW_ID = 'calendar-composer-preview';

export interface CalendarComposerPreview {
  start: string;
  end: string;
  allDay: boolean;
  title: string;
  calendarId?: string;
  calendar?: CalendarSource;
  color: string;
}

/** One draft start can request navigation once across grid/Agenda host remounts. */
export function createComposerPreviewNavigation() {
  let followed: { owner: symbol; start: string } | undefined;
  return (owner: symbol, start: string) => {
    if (followed?.owner === owner && followed.start === start) return false;
    followed = { owner, start };
    return true;
  };
}

/** An unsaved projection replaces only the edited occurrence, never its cached source. */
export function projectComposerPreview(
  events: CalendarEvent[],
  preview: CalendarComposerPreview | undefined,
  original: CalendarEvent | undefined
): CalendarEvent[] {
  if (!preview) return events;
  const source =
    preview.calendar ??
    (preview.calendarId === undefined ||
    preview.calendarId === original?.calendar.id
      ? original?.calendar
      : undefined) ??
    DEFAULT_CALENDAR_SOURCE;
  const calendar = {
    ...source,
    id:
      preview.calendarId ?? original?.calendar.id ?? DEFAULT_CALENDAR_SOURCE.id,
    color: preview.color,
  };
  const event: CalendarEvent = {
    id: COMPOSER_PREVIEW_ID,
    eventId: COMPOSER_PREVIEW_ID,
    occurrenceKey: preview.start,
    isCancelled: false,
    isReadOnly: true,
    attendees: [],
    guestPolicy: DEFAULT_GUEST_POLICY,
    viewerCan: NO_VIEWER_CAPABILITIES,
    sourceCalendarIds: [],
    recurrenceLines: [],
    ...original,
    visibleCalendars: [calendar],
    start: preview.start,
    end: preview.end,
    allDay: preview.allDay,
    title: preview.title,
    calendarId: preview.calendarId ?? original?.calendarId,
    calendar,
  };
  return [...events.filter((item) => item.id !== original?.id), event];
}
