import type { CalendarSource } from '../../../../calendar/types';
import { HEADER_FIXTURE } from '../fixture-state';

export * from '../../../../../features/calendar/components/CalendarViewContext';

// The viewer's one calendar, for the sidebar's Calendars section.
const SOURCES: CalendarSource[] = [
  {
    id: 'calendar-work',
    name: 'Work',
    color: '#5c8aee',
    emailAddress: 'viewer@example.com',
    emailLinkId: 'link-viewer',
  },
];
const SOURCE_BY_ID = new Map(SOURCES.map((source) => [source.id, source]));

export function useCalendarView() {
  return {
    displaySettings: {
      weekStartsOn: 0,
      showWeekends: true,
      timeFormat: '12-hour',
      get periodView() {
        return HEADER_FIXTURE.view();
      },
    },
    sources: () => SOURCES,
    sourceById: () => SOURCE_BY_ID,
    sourcesReady: () => true,
    hiddenSourceIds: () => new Set<string>(),
    isSourceVisible: () => true,
    setSourceVisibility: () => {},
    setSourcesVisibility: () => {},
    teamOooMembers: () => [],
    selectedEvent: () => undefined,
    selectEvent: () => {},
    closeEventDetails: () => {},
    setShowWeekends: () => {},
    setTimeFormat: () => {},
    setWeekStartsOn: () => {},
  };
}
