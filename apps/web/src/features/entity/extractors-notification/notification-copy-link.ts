import { copyCalendarEventMentionTarget } from '@app/features/calendar-view/copy-event-mention';
import { toast } from '@core/component/Toast/Toast';
import { buildSimpleEntityUrl } from '@core/util/url';
import { getWebOrigin } from '@core/util/webOrigin';
import {
  getChannelNotificationParams,
  type UnifiedNotification,
} from '@notifications';
import { projectRouteId } from '../../projects/core/route';

/**
 * Copy the link to whatever a notification points at, from the notification
 * context menus' copy row, which closes the menu. Resolves to
 * whether the link reached the clipboard; failures toast.
 *
 * The calendar is a singleton block, so an event has no `/app/calendar_event`
 * route to address it by id — a reminder copies the calendar's deep link for
 * the occurrence it fired for, with the mention flavor behind it so a paste
 * into an editor stays a live mention.
 */
export async function copyNotificationLink(
  notification: UnifiedNotification
): Promise<boolean> {
  const metadata = notification.notification_metadata;
  if (metadata.tag === 'calendar_event_reminder') {
    return copyCalendarEventMentionTarget(
      {
        eventId: metadata.content.eventId,
        title: metadata.content.title,
        occurrenceKey: metadata.content.occurrenceKey,
      },
      { silent: true }
    );
  }
  if (metadata.tag === 'calendar_event_join_request') {
    return copyCalendarEventMentionTarget(
      {
        eventId: metadata.content.eventId,
        title: metadata.content.title,
      },
      { silent: true }
    );
  }
  const url = notificationUrl(notification);
  return url ? copyText(url) : false;
}

/** Whether a notification points somewhere `copyNotificationLink` can copy. */
export function hasNotificationLink(notification: UnifiedNotification) {
  const { tag } = notification.notification_metadata;
  return (
    tag === 'calendar_event_reminder' ||
    tag === 'calendar_event_join_request' ||
    notificationUrl(notification) !== undefined
  );
}

function notificationUrl(
  notification: UnifiedNotification
): string | undefined {
  const metadata = notification.notification_metadata;
  // Items have no route of their own; the link opens Passwords.
  if (metadata.tag === 'password_access_requested')
    return `${getWebOrigin()}/app/passwords`;
  if (metadata.tag === 'reminder') {
    // Only email reminders have something to link to.
    if (notification.entity_type !== 'email_thread') return undefined;
    return buildSimpleEntityUrl({ type: 'email', id: notification.entity_id });
  }
  // A runtime or team has no page of its own to link to.
  if (
    notification.entity_type === 'harness' ||
    notification.entity_type === 'team'
  )
    return undefined;
  const { params } = getChannelNotificationParams(notification);
  return buildSimpleEntityUrl(
    metadata.tag === 'initiative_discussion'
      ? {
          type: 'component',
          id: projectRouteId({
            id: notification.entity_id,
            section: 'overview',
            discussionId: metadata.content.messageId,
          }),
        }
      : { type: notification.entity_type, id: notification.entity_id },
    params
  );
}

async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    toast.failure('Could not copy link');
    return false;
  }
}
