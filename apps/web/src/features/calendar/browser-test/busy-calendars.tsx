import '@fontsource-variable/inter';
import '../../../index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  useAvailabilityCalendarsQuery,
  useSetAvailabilityCalendarMutation,
} from '@queries/calendar/availability';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Layer } from '@ui';
import { render } from 'solid-js/web';
import { MobileBusyCalendars } from '../../calendar-view/views/mobile/busy-calendars';
import type { CalendarSource } from '../types';

document.documentElement.dataset.touchDevice = String(isTouchDevice());
const theme = new URLSearchParams(location.search).get('theme');
if (theme) applyTheme(theme === 'dark' ? 'Macro Dark' : 'Macro Light');

// Two connected accounts that each subscribe to Google's holidays, so both
// lists hold a calendar of the same name.
const SOURCES: CalendarSource[] = [
  {
    id: 'calendar-viewer',
    name: 'viewer@example.com',
    color: '#5c8aee',
    emailAddress: 'viewer@example.com',
    emailLinkId: 'link-viewer',
    isPrimary: true,
  },
  {
    id: 'holidays-viewer',
    name: 'Holidays in United States',
    color: '#0b8043',
    emailAddress: 'viewer@example.com',
    emailLinkId: 'link-viewer',
    isSubscription: true,
  },
  {
    id: 'calendar-work',
    name: 'work@example.com',
    color: '#d50000',
    emailAddress: 'work@example.com',
    emailLinkId: 'link-work',
    isPrimary: true,
  },
  {
    id: 'holidays-work',
    name: 'Holidays in United States',
    color: '#0b8043',
    emailAddress: 'work@example.com',
    emailLinkId: 'link-work',
    isSubscription: true,
  },
];

/** The Busy list as the phone Settings page mounts it, over its query and mutation. */
function BusyCalendars() {
  const busy = useAvailabilityCalendarsQuery(useUserId());
  const setBusy = useSetAvailabilityCalendarMutation();
  return (
    <main class="min-h-screen bg-page px-3 py-2 text-ink">
      <Layer depth={2}>
        <MobileBusyCalendars sources={SOURCES} busy={busy} setBusy={setBusy} />
      </Layer>
    </main>
  );
}

function Fixture() {
  return (
    <QueryClientProvider client={queryClient}>
      <BusyCalendars />
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
