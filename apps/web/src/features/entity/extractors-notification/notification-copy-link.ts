import { copyCalendarEventMentionTarget } from '@app/features/calendar-view/copy-event-mention';
import { getEntityUrl } from '@app/features/next-soup/actions/entity-url';
import { toast } from '@core/component/Toast/Toast';
import { fileTypeToBlockName } from '@core/constant/allBlocks';
import { COMMENT_LINK_PARAM } from '@core/messages/comment-link';
import { buildSimpleEntityUrl } from '@core/util/url';
import { getWebOrigin } from '@core/util/webOrigin';
import {
  getChannelNotificationParams,
  type UnifiedNotification,
} from '@notifications';
import { joinedTeamId } from '@notifications/team-member-joined';
import { projectRouteId } from '../../projects/core/route';
import type { EntityData } from '../types/entity';

/**
 * Copy the link to whatever a notification points at, from the notification
 * context menus' copy row, which closes the menu. Resolves to
 * whether the link reached the clipboard; failures toast.
 *
 * The calendar is a singleton block, so an event has no `/app/calendar_event`
 * route to address it by id — an event notification copies the calendar's
 * deep link (a reminder's, for the occurrence it fired for), with the mention
 * flavor behind it so a paste into an editor stays a live mention.
 *
 * `entity` is the item the notification's row shows; with it, the link is the
 * one Home's Copy Link gives that item.
 */
export async function copyNotificationLink(
  notification: UnifiedNotification,
  entity?: EntityData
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
  if (notification.entity_type === 'calendar_event') {
    return copyCalendarEventMentionTarget(
      {
        eventId: notification.entity_id,
        title: entity?.name || '(No title)',
      },
      { silent: true }
    );
  }
  const url = notificationUrl(notification, entity);
  return url ? copyText(url) : false;
}

/** Whether a notification points somewhere `copyNotificationLink` can copy. */
export function hasNotificationLink(
  notification: UnifiedNotification,
  entity?: EntityData
) {
  const { tag } = notification.notification_metadata;
  return (
    tag === 'calendar_event_reminder' ||
    tag === 'calendar_event_join_request' ||
    notification.entity_type === 'calendar_event' ||
    notificationUrl(notification, entity) !== undefined
  );
}

function notificationUrl(
  notification: UnifiedNotification,
  entity?: EntityData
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
  const teamId = joinedTeamId(notification);
  if (teamId)
    return `${getWebOrigin()}/app/settings/team-members/${encodeURIComponent(teamId)}`;
  // Other runtime and team notices have no page of their own to link to.
  if (
    notification.entity_type === 'harness' ||
    notification.entity_type === 'team'
  )
    return undefined;
  if (metadata.tag === 'initiative_discussion')
    return buildSimpleEntityUrl({
      type: 'component',
      id: projectRouteId({
        id: notification.entity_id,
        section: 'overview',
        discussionId: metadata.content.messageId,
      }),
    });
  // A Customers record opens at the Discussion message it is about.
  if (
    notification.entity_type === 'crm_company' ||
    notification.entity_type === 'crm_contact'
  )
    return buildSimpleEntityUrl(
      {
        type: fileTypeToBlockName(notification.entity_type),
        id: notification.entity_id,
      },
      metadata.tag === 'crm_discussion'
        ? { [COMMENT_LINK_PARAM]: metadata.content.messageId }
        : undefined
    );
  // A channel notification links the message it is about.
  const { params } = getChannelNotificationParams(notification);
  if (params)
    return buildSimpleEntityUrl(
      { type: notification.entity_type, id: notification.entity_id },
      params
    );
  if (entity) return getEntityUrl(entity);
  return buildSimpleEntityUrl({
    type: notificationRouteType(notification),
    id: notification.entity_id,
  });
}

/**
 * The route for what a notification is about, when its row's item is not at
 * hand: notification entity types are not routes. A document takes its kind
 * from the notification, as Home takes it from the item; the markdown block's
 * own notification list is the one caller without the item, so a document
 * that names no kind is markdown.
 */
function notificationRouteType(notification: UnifiedNotification): string {
  if (notification.entity_type === 'email_thread') return 'email';
  if (notification.entity_type !== 'document') return notification.entity_type;
  const { content } = notification.notification_metadata;
  const fileType =
    content && 'fileType' in content ? content.fileType : undefined;
  const subType = content && 'subType' in content ? content.subType : undefined;
  const subTypeName = typeof subType === 'string' ? subType : subType?.type;
  const blockSubType =
    subTypeName === 'initiative_description' ? undefined : subTypeName;
  return fileTypeToBlockName(blockSubType ?? fileType ?? 'md');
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
