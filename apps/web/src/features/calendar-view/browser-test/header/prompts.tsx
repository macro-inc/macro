import '@fontsource-variable/inter';
import '../../../../index.css';
import { CalendarTimeZonePrompt } from '@app/features/calendar-time-zone/views/time-zone-prompt';
import { NotificationToastTrigger } from '@app/features/notifications/components/BrowserNotificationModal';
import type { SupportedNotificationSettings } from '@app/features/notifications/notification-settings';
import { interfaceLanguageReady } from '@app/lib/i18n';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { Match, Switch } from 'solid-js';
import { render } from 'solid-js/web';
import { macroLightTheme } from '../../../theme/themes/macro-light';

for (const [token, value] of Object.entries(macroLightTheme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}
document.documentElement.dataset.themeLight = 'true';

// `?prompt=time-zone` asks to switch to the device's zone; `?prompt=notifications`
// asks to turn on notifications, which the browser then refuses.
const prompt = new URLSearchParams(location.search).get('prompt');

const notifications: SupportedNotificationSettings = {
  isSupported: true,
  isEnabled: () => false,
  canPrompt: () => true,
  toggle: () => Promise.resolve(),
  shouldPrompt: () => true,
  dismissPrompt: () => {},
};

// The app's first render waits for the interface language too (`index.tsx`).
await interfaceLanguageReady(10_000);

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <>
        <Switch>
          <Match when={prompt === 'time-zone'}>
            <CalendarTimeZonePrompt />
          </Match>
          <Match when={prompt === 'notifications'}>
            <NotificationToastTrigger settings={notifications} />
          </Match>
        </Switch>
        <ToastRegion />
      </>
    ),
    root
  );
