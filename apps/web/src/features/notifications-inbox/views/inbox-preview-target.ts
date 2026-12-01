import type { CalendarPreviewSelection } from '@app/features/next-soup/utils';
import {
  type PreviewPanelSelection,
  previewBlockTarget,
} from '@components/app/previewTarget';
import { COMMENT_LINK_PARAM } from '@core/messages/comment-link';
import type { EntityData } from '@entity';
import {
  crmDiscussionMessageId,
  getCrmDiscussionMessage,
} from '@notifications/crm-discussion-notification';
import type { UnifiedNotification } from '@notifications/types';
import type { NotificationInboxRow } from '../context/notifications-inbox-context';
import { agentTurnParams } from '../primitives/notification-location';
import { rowChannelName, rowEntity } from '../primitives/row-entity';

/**
 * What the preview pane can show inline; calendar events show through the
 * view's calendar route, and projects open in their own view.
 */
const previewSelection = (
  entity: EntityData
): PreviewPanelSelection | undefined =>
  entity.type === 'calendar_event' ||
  entity.type === 'initiative' ||
  entity.type === 'harness' ||
  entity.type === 'team'
    ? undefined
    : entity;

/**
 * A calendar event row as the Calendar reads it: its notifications, such as
 * a reminder naming the occurrence, behind an accessor.
 */
export const calendarSelection = (
  entity: ReturnType<typeof rowEntity>
): CalendarPreviewSelection | undefined => {
  if (entity.type !== 'calendar_event') return undefined;
  const { notifications } = entity;
  return {
    ...entity,
    notifications:
      typeof notifications === 'function'
        ? notifications
        : () => notifications ?? [],
  };
};

/**
 * What the preview shows for a row or one of its notifications; undefined when
 * it has no inline preview. An agent's notification opens at its turn, and a
 * company or contact at its comment. A channel is named as the row names it
 * until the channel loads.
 */
export const previewTargetFor = (
  row: NotificationInboxRow,
  notification?: UnifiedNotification
) => {
  const entity = previewSelection(rowEntity(row, notification));
  if (!entity) return undefined;
  const target = previewBlockTarget(entity);
  // A chosen notification names its own message, done or not; the row's is the
  // one a list's open of the row lands on, too.
  const message = notification
    ? crmDiscussionMessageId(notification)
    : getCrmDiscussionMessage({
        type: row.content.entity.type,
        notifications: () => row.content.notifications,
      });
  const params =
    (notification && agentTurnParams(notification)) ??
    (message ? { [COMMENT_LINK_PARAM]: message } : undefined);
  const fallbackName =
    target.blockType === 'channel'
      ? rowChannelName(row, notification)
      : undefined;
  return {
    ...target,
    ...(params && { params }),
    ...(fallbackName && { fallbackName }),
  };
};
