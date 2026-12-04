import '@fontsource-variable/inter';
import '../../../index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { toast } from '@core/component/Toast/Toast';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  useAvailabilityCalendarsQuery,
  useSetAvailabilityCalendarMutation,
} from '@queries/calendar/availability';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Layer } from '@ui';
import { onMount } from 'solid-js';
import { render } from 'solid-js/web';
import { MobileBusyCalendars } from '../../calendar-view/views/mobile/busy-calendars';
import { CalendarSettingsScroll } from '../../calendar-view/views/mobile/calendar-settings-parts';
import type { CalendarSource } from '../types';

document.documentElement.dataset.touchDevice = String(isTouchDevice());
const params = new URLSearchParams(location.search);
const theme = params.get('theme');
if (theme) applyTheme(theme === 'dark' ? 'Macro Dark' : 'Macro Light');
// `?prompt` shows Enable notifications above a dock as tall as the app's,
// over a third account's calendars, so the list runs under the prompt.
const withPrompt = params.has('prompt');
if (withPrompt)
  document.documentElement.style.setProperty(
    '--mobile-content-inset-bottom',
    '116px'
  );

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

const OUTLOOK_SOURCES: CalendarSource[] = [
  'Calendar',
  'Birthdays',
  'Team',
  'Projects',
  'Travel',
  'United States holidays',
].map((name, index) => ({
  id: `outlook-${index}`,
  name,
  color: '#8e24aa',
  emailAddress: 'outlook@example.com',
  emailLinkId: 'link-outlook',
  isPrimary: index === 0,
}));

/** The Busy list as the phone Settings page mounts it, over its query and mutation. */
function BusyCalendars() {
  const busy = useAvailabilityCalendarsQuery(useUserId());
  const setBusy = useSetAvailabilityCalendarMutation();
  return (
    <main class="flex h-dvh flex-col bg-page text-ink">
      <Layer depth={2}>
        <CalendarSettingsScroll>
          <MobileBusyCalendars
            sources={withPrompt ? [...SOURCES, ...OUTLOOK_SOURCES] : SOURCES}
            busy={busy}
            setBusy={setBusy}
          />
        </CalendarSettingsScroll>
      </Layer>
    </main>
  );
}

function showNotificationsPrompt() {
  toast.custom(
    {
      title: 'Enable notifications',
      dismissLabel: 'Not now',
      content: () =>
        'Get notified about new messages, mentions, comments, and emails.',
      actions: [{ label: 'Enable', onClick: () => {} }],
    },
    { persistent: true, region: 'mobile-prompt-region' }
  );
}

function Fixture() {
  onMount(() => {
    if (withPrompt) showNotificationsPrompt();
  });
  return (
    <QueryClientProvider client={queryClient}>
      <BusyCalendars />
      <ToastRegion />
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
