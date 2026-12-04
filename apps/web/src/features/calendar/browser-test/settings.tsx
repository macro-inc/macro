import '@fontsource-variable/inter';
import '../../../index.css';
import { MobileCalendarSettingsPage } from '@app/features/calendar-view/views/mobile/calendar-settings-page';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { CalendarSettings } from '../calendar-settings';
import { useCalendarSources } from '../hooks/use-calendar-sources';
import { provideCalendarView } from './stubs/calendar-contexts';
import { VIEWER_ID } from './stubs/user-context';

document.documentElement.dataset.touchDevice = String(isTouchDevice());
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER_ID,
  authenticated: true,
});

/** `?surface=phone` shows the phone's Calendar settings page instead of Settings → Calendar. */
const PHONE = new URLSearchParams(location.search).get('surface') === 'phone';

/** The phone page reads its calendars and display settings from the calendar view, as the app's does. */
function PhonePage() {
  const { sources } = useCalendarSources();
  provideCalendarView({
    sources,
    displaySettings: { weekStartsOn: 0, timeFormat: '12-hour' },
  });
  return <MobileCalendarSettingsPage onBack={() => {}} />;
}

function Fixture() {
  return (
    <QueryClientProvider client={queryClient}>
      <main class="flex h-dvh flex-col overflow-y-auto bg-page text-ink">
        {PHONE ? <PhonePage /> : <CalendarSettings />}
      </main>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
