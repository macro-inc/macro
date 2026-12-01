import { copyCalendarEventMentionTarget } from '@app/features/calendar-view/copy-event-mention';
import { copyablePrivateLinkTarget } from '@app/features/private-links/copy-private-link';
import type { PrivateLinkTarget } from '@app/features/private-links/core/private-link';
import { toast } from '@core/component/Toast/Toast';
import { buildSimpleEntityUrl } from '@core/util/url';
import { getWebOrigin } from '@core/util/webOrigin';
import {
  getChannelNotificationParams,
  type UnifiedNotification,
} from '@notifications';
import { projectRouteId } from '../../projects/core/route';

/**
 * Copy the link to whatever a notification points at.
 *
 * The calendar is a singleton block, so an event has no `/app/calendar_event`
 * route to address it by id — a reminder copies the calendar's deep link for
 * the occurrence it fired for, with the mention flavor behind it so a paste
 * into an editor stays a live mention.
 */
export async function copyNotificationLink(notification: UnifiedNotification) {
  const metadata = notification.notification_metadata;
  if (metadata.tag === 'calendar_event_reminder') {
    await copyCalendarEventMentionTarget({
      eventId: metadata.content.eventId,
      title: metadata.content.title,
      occurrenceKey: metadata.content.occurrenceKey,
    });
    return;
  }
  if (metadata.tag === 'calendar_event_join_request') {
    await copyCalendarEventMentionTarget({
      eventId: metadata.content.eventId,
      title: metadata.content.title,
    });
    return;
  }
  // Items have no route of their own; the link opens Passwords.
  if (metadata.tag === 'password_access_requested') {
    await navigator.clipboard.writeText(`${getWebOrigin()}/app/passwords`);
    toast.success('Link copied to clipboard');
    return;
  }
  if (metadata.tag === 'reminder') {
    if (notification.entity_type !== 'email_thread') return;
    await navigator.clipboard.writeText(
      buildSimpleEntityUrl({ type: 'email', id: notification.entity_id })
    );
    toast.success('Link copied to clipboard');
    return;
  }

  const { params } = getChannelNotificationParams(notification);
  await navigator.clipboard.writeText(
    buildSimpleEntityUrl(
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
    )
  );
  toast.success('Link copied to clipboard');
}

/**
 * The private link for what a notification points at, opening where its
 * ordinary link opens. Only an item's own link has one: calendar events,
 * Passwords, reminders and project discussions copy other kinds of link.
 */
export function notificationPrivateLinkTarget(
  notification: UnifiedNotification
): PrivateLinkTarget | undefined {
  const tag = notification.notification_metadata.tag;
  if (
    tag === 'calendar_event_reminder' ||
    tag === 'calendar_event_join_request' ||
    tag === 'password_access_requested' ||
    tag === 'reminder' ||
    tag === 'initiative_discussion'
  )
    return undefined;

  const { params } = getChannelNotificationParams(notification);
  return copyablePrivateLinkTarget(
    notification.entity_type,
    notification.entity_id,
    buildSimpleEntityUrl(
      { type: notification.entity_type, id: notification.entity_id },
      params
    )
  );
}
