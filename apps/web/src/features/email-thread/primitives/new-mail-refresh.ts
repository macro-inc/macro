import { fireAndForget } from '@core/util/fireAndForget';
import { createEffectOnEntityTypeNotification } from '@notifications/notification-helpers';
import type { NotificationSource } from '@notifications/notification-source';
import type { EmailThreadSource } from '../context/email-thread-context';

/** Reads the open thread again when new mail lands in it. */
export function refreshOnNewMail(
  notifications: Pick<NotificationSource, 'subscribe'>,
  source: Pick<EmailThreadSource, 'thread' | 'refresh'>
) {
  // Notifications name a thread `email_thread`, not the app's `email`.
  createEffectOnEntityTypeNotification(
    notifications,
    'email_thread',
    (notification) => {
      const meta = notification.notification_metadata;
      if (
        meta.tag === 'new_email' &&
        meta.content.threadId === source.thread()?.db_id
      )
        fireAndForget(source.refresh(), 'email-thread');
    }
  );
}
