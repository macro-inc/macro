import '@fontsource-variable/inter';
import '../../../../index.css';
import { CalendarPermissionPrompt } from '@app/features/auth/CalendarPermissionPrompt';
import { TurnOffCalendarDialog } from '@app/features/calendar/components/TurnOffCalendarDialog';
import { CalendarTimeZonePrompt } from '@app/features/calendar-time-zone/views/time-zone-prompt';
import { NotificationToastTrigger } from '@app/features/notifications/components/BrowserNotificationModal';
import type { SupportedNotificationSettings } from '@app/features/notifications/notification-settings';
import { interfaceLanguageReady, setInterfaceLanguage } from '@app/lib/i18n';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { emailKeys } from '@queries/email/keys';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { Match, Switch } from 'solid-js';
import { render } from 'solid-js/web';
import { macroLightTheme } from '../../../theme/themes/macro-light';

for (const [token, value] of Object.entries(macroLightTheme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}
document.documentElement.dataset.themeLight = 'true';

// `?prompt=time-zone` asks to switch to the device's zone; `?prompt=notifications`
// asks to turn on notifications, which the browser then refuses;
// `?prompt=turn-off` confirms turning a calendar off, in English with
// `&english` as Settings → Email shows it. No one is signed in, so turning it off fails.
// `?prompt=calendar&viewer` asks the signed-in viewer to enable calendar for
// their inbox.
// `&late` opens a prompt before the interface language's messages arrive.
const params = new URLSearchParams(location.search);
const prompt = params.get('prompt');
const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
});

queryClient.setQueryData(emailKeys.links('macro|viewer').queryKey, {
  links: [
    {
      id: 'link-viewer',
      provider: 'GMAIL',
      macro_id: 'macro|viewer',
      email_address: 'viewer@example.com',
      needs_calendar_permission: true,
      needs_reauth: false,
      calendar_disabled: false,
      has_calendar_data: false,
      is_primary: true,
    },
  ],
});

const notifications: SupportedNotificationSettings = {
  isSupported: true,
  isEnabled: () => false,
  canPrompt: () => true,
  toggle: () => Promise.resolve(),
  shouldPrompt: () => true,
  dismissPrompt: () => {},
};

// The app's first render waits for the interface language too (`index.tsx`),
// for a second: `&late` renders at once, as the app does when that runs out.
if (!params.has('late')) await interfaceLanguageReady(10_000);

// A test switches the language as the account's setting does once it loads.
Object.assign(window, { setInterfaceLanguage });

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <Switch>
          <Match when={prompt === 'time-zone'}>
            <CalendarTimeZonePrompt />
          </Match>
          <Match when={prompt === 'calendar'}>
            <CalendarPermissionPrompt />
          </Match>
          <Match when={prompt === 'notifications'}>
            <NotificationToastTrigger settings={notifications} />
          </Match>
          <Match when={prompt === 'turn-off'}>
            <TurnOffCalendarDialog
              target={{
                linkId: 'link-viewer',
                emailAddress: 'viewer@example.com',
              }}
              onClose={() => {}}
              english={params.has('english')}
            />
          </Match>
        </Switch>
        <ToastRegion />
      </QueryClientProvider>
    ),
    root
  );
