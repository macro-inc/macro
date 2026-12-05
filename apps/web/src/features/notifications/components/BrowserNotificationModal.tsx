import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { useTutorialCompleted } from '@core/context/user';
import { isMobile } from '@core/mobile/isMobile';
import { isPlatform } from '@core/util/platform';
import Bell from '@icon/system/regular/bell.svg';
import { useIsAuthenticated } from '@queries/auth';
import { createMemo, onCleanup, onMount, Show } from 'solid-js';
import {
  type SupportedNotificationSettings,
  useNotificationSettings,
} from '../notification-settings';
import { notificationsBlockedMessage } from '../notifications-blocked-message';

export const BrowserNotificationModal = () => {
  const settings = useNotificationSettings();
  const isAuthenticated = useIsAuthenticated();
  const tutorialCompleted = useTutorialCompleted();

  if (!settings.isSupported) return null;

  const shouldShow = createMemo(
    () =>
      !import.meta.env.DEV &&
      !isPlatform('ios') &&
      settings.shouldPrompt() &&
      isAuthenticated() &&
      !!tutorialCompleted()
  );

  return (
    <Show when={shouldShow()}>
      <NotificationToastTrigger settings={settings} />
    </Show>
  );
};

export function NotificationToastTrigger(props: {
  settings: SupportedNotificationSettings;
}) {
  onMount(() => {
    const toastId = toast.custom(
      {
        // Read as the toast renders, so a language that arrives or changes
        // after the prompt opens reaches its title and buttons too.
        get title() {
          return t('notificationsInbox.promptTitle');
        },
        get dismissLabel() {
          return t('notificationsInbox.promptNotNow');
        },
        icon: Bell,
        color: 'var(--color-accent)',
        content: () => (
          <div class="text-xs text-ink-extra-muted">
            {t('notificationsInbox.promptContent')}
          </div>
        ),
        actions: [
          {
            get label() {
              return t('notificationsInbox.promptAction');
            },
            onClick: async () => {
              try {
                await props.settings.toggle(true);
                if (!props.settings.isEnabled()) {
                  toast.failure(notificationsBlockedMessage());
                }
              } catch (error) {
                console.error('Failed to enable notifications:', error);
              }
              toast.dismiss(toastId);
            },
          },
        ],
      },
      {
        persistent: true,
        region: isMobile() ? 'mobile-prompt-region' : 'prompt-region',
        // Closing the prompt is a decline, so don't ask again on the next load.
        onUserDismiss: () => props.settings.dismissPrompt(),
      }
    );
    // Leaving the app's pages for one without its chrome, such as a booking
    // page, takes the prompt away; it is asked again on the way back.
    onCleanup(() => toast.dismiss(toastId));
  });

  return null;
}
