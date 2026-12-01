import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { channelThreadRootId } from '@notifications/channel-thread-root';
import type { UnifiedNotification } from '@notifications/types';
import { match, P } from 'ts-pattern';
import { insertIntoMissingSoupFeeds } from '../soup/graphql/feed-inserts';
import {
  bumpSoupEntityNotifiedAt,
  type SoupEntityTag,
} from '../soup/normalized-cache';

function notificationEntityTypeToSoupTag(
  entityType: UnifiedNotification['entity_type']
): SoupEntityTag | null {
  return match(entityType)
    .with('document', () => 'document' as const)
    .with('chat', () => 'chat' as const)
    .with('channel', () => 'channel' as const)
    .with('project', () => 'project' as const)
    .with('email_thread', () => 'emailThread' as const)
    .with('foreign_entity', () => 'foreignEntity' as const)
    .with('calendar_event', () => 'calendarEvent' as const)
    .with('agent_session', () => 'agentSession' as const)
    .with(
      P.union(
        'user',
        'reminder',
        'team',
        'call',
        'channel_message',
        'static_file',
        'crm_company',
        'crm_contact',
        'crm_pipeline',
        'skill',
        'database',
        'database_row',
        'form',
        'scheduled_action',
        'initiative',
        'external_chat',
        'harness'
      ),
      () => null
    )
    .exhaustive(() => null);
}

/** Keep the notified_at Soup lists live as notifications arrive. */
export function updateSoupForNotification(notification: UnifiedNotification) {
  const soupTag = notificationEntityTypeToSoupTag(notification.entity_type);
  if (!soupTag) return;

  // Mentions, replies, and reactions belong to the thread's Home row.
  // The floor also protects against older pages that are already in flight.
  const threadRootId = channelThreadRootId(notification);
  if (notification.created_at) {
    bumpSoupEntityNotifiedAt(
      threadRootId ?? notification.entity_id,
      notification.created_at
    );
  }
  // GraphQL notified feeds take a row they do not hold from one by-id read,
  // ordered by the floor above, rather than reading the whole feed again.
  if (!threadRootId) {
    fireAndForget(
      insertIntoMissingSoupFeeds(
        soupTag,
        notification.entity_id,
        'notified_at',
        {
          context: Telemetry.captureContext(),
          // A done notification is never listed on its entity's row.
          notificationId:
            notification.state === 'done' ? undefined : notification.id,
        }
      ),
      'notification-soup'
    );
  }
}
