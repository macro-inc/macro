import { CALENDAR_PERIODS } from '@app/features/calendar/core/periods';
import type { CalendarPeriodView } from '@app/features/calendar/types';
import type { EntityData } from '@entity';
import { createSignal } from 'solid-js';

const params = new URLSearchParams(location.search);
const [sidebarClosed, setSidebarClosed] = createSignal(
  params.get('sidebar') === 'closed'
);
const [searchEnabled, setSearchEnabled] = createSignal(
  params.get('search') !== 'off'
);
const [view, setView] = createSignal<CalendarPeriodView>(
  CALENDAR_PERIODS.find((period) => period === params.get('view')) ??
    'dayGridMonth'
);

const [searchResults, setSearchResults] = createSignal<EntityData[]>([]);

/** The page's setup: read from its URL, then changed by the test in place. */
export const HEADER_FIXTURE = {
  sidebarClosed,
  setSidebarClosed,
  searchEnabled,
  setSearchEnabled,
  view,
  setView,
  searchResults,
  setSearchResults,
};
