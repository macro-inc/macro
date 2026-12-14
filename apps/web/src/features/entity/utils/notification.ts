import { providerIdentity } from '@app/features/external-chat/providers/identity';
import { ENABLE_DOCUMENT_MENTION_NOTIFICATIONS } from '@core/constant/featureFlags';
import type { Entity, NotificationType } from '@core/types';
import {
  accountManagerNoticeAction,
  channelMessagePreview,
  stoppedAgentsText,
} from '@notifications/notification-metadata';
import type { NotificationStack } from '@notifications/notification-stacking';
import type { UnifiedNotification } from '@notifications/types';
import type { ItemEntity } from '@queries/preview';
import type { UserUnsubscribe } from '@service-notification/generated/schemas/userUnsubscribe';
import { unwrap } from 'solid-js/store';
import { match, P } from 'ts-pattern';
import type { EntityData } from '../types/entity';
import type { Notification } from '../types/notification';

type CallStartedNotificationMetadata = {
  tag: 'call_started';
  content: {
    channel_name?: string | null;
  };
};

type KnownNotificationMetadata =
  | UnifiedNotification['notification_metadata']
  | CallStartedNotificationMetadata;

const CHANNEL_NOTIFICATION_TYPES = [
  'channel_mention',
  'channel_message_send',
  'channel_message_reaction',
  'channel_message_reply',
  'document_mention',
  'channel_access_requested',
] as const;

export function notificationIsRead(notification: UnifiedNotification): boolean {
  if (notification.state !== 'unseen') return true;

  if (notification.entity_type === 'channel') {
    const notificationType = notification.notification_metadata?.tag ?? '';
    if (
      !(CHANNEL_NOTIFICATION_TYPES as readonly string[]).includes(
        notificationType
      )
    ) {
      return true;
    }
  }

  return false;
}

export function toNotificationEntity(entity: EntityData): Entity {
  if (entity.type === 'email') {
    return { type: 'email_thread', id: entity.id };
  }

  if (entity.type === 'foreign') {
    return { type: 'foreign_entity', id: entity.id };
  }

  if (entity.type === 'channel_message' || entity.type === 'channel_thread') {
    return { type: 'channel', id: entity.channelId };
  }

  return entity;
}

/**
 * Item types the notification service can mute. Keep aligned with
 * `MUTED_ENTITY_TYPE_LABELS` and the events that actually fan out.
 */
const MUTEABLE_ITEM_TYPES = new Set([
  'calendar_event',
  'call',
  'channel',
  'chat',
  'document',
  'email_thread',
  'foreign_entity',
  'project',
  'reminder',
  'initiative',
  'crm_company',
  'crm_contact',
]);

/**
 * Canonical unsubscribe `item_type`. Frontend rows use `email` / `foreign`;
 * notifications and the mute API store `email_thread` / `foreign_entity`.
 */
export function normalizeMuteItemType(type: string): string {
  return match(type)
    .with('email', () => 'email_thread')
    .with('foreign', () => 'foreign_entity')
    .otherwise((value) => value);
}

/**
 * The unsubscribe row that mutes notifications for this entity.
 *
 * Uses {@link toNotificationEntity} so the stored item matches the
 * notification's primary entity — outbound delivery filters unsubscribes by
 * that entity's `item_id`. Channel threads therefore mute the parent
 * channel, which is also how their notifications are attached.
 */
export function muteItemForEntity(
  entity: EntityData
): UserUnsubscribe | undefined {
  return muteItemForRef(toNotificationEntity(entity));
}

/** Same mapping for a bare id/type (favorites, already-canonical refs). */
export function muteItemForRef(entity: {
  id: string;
  type: string;
}): UserUnsubscribe | undefined {
  const item_type = normalizeMuteItemType(entity.type);
  if (!MUTEABLE_ITEM_TYPES.has(item_type)) return undefined;
  return { item_id: entity.id, item_type };
}

/**
 * Preview fetch key for a muted item. Only types the preview pipeline
 * actually serves — reminder and GitHub have no batch preview fetcher.
 */
export function muteItemPreviewEntity(
  item: UserUnsubscribe
): ItemEntity | undefined {
  return match<string, ItemEntity | undefined>(
    normalizeMuteItemType(item.item_type)
  )
    .with('email_thread', () => ({ id: item.item_id, type: 'email' }))
    .with(
      'channel',
      'calendar_event',
      'document',
      'chat',
      'project',
      'call',
      (type) => ({ id: item.item_id, type })
    )
    .otherwise(() => undefined);
}

export type MuteItemFallbackIconType =
  | 'calendar'
  | 'call'
  | 'channel'
  | 'chat'
  | 'default'
  | 'email'
  | 'githubPullRequest'
  | 'md'
  | 'project'
  | 'reminder';

/** Icon used before a preview loads, or when the type has no preview. */
export function muteItemFallbackIconType(
  itemType: string
): MuteItemFallbackIconType {
  return match(normalizeMuteItemType(itemType))
    .with('channel', 'chat', 'call', 'project', 'reminder', (type) => type)
    .with('document', () => 'md' as const)
    .with('email_thread', () => 'email' as const)
    .with('calendar_event', () => 'calendar' as const)
    .with('foreign_entity', () => 'githubPullRequest' as const)
    .otherwise(() => 'default' as const);
}

/**
 * The viewer's notification preferences by normalized item type, then item
 * id, each item's entries in list order. Build it once per list: scanning the
 * list for every item checked is quadratic over thousands of entries.
 */
export type MutePreferences = ReadonlyMap<
  string,
  ReadonlyMap<string, readonly UserUnsubscribe[]>
>;

export function indexMutePreferences(
  preferences: readonly UserUnsubscribe[]
): MutePreferences {
  const byType = new Map<string, Map<string, UserUnsubscribe[]>>();

  // Query data is a store proxy; read it raw rather than through a proxy
  // per field. Callers track the query's data, which each change replaces.
  for (const entry of unwrap(preferences)) {
    const type = normalizeMuteItemType(entry.item_type);
    let byId = byType.get(type);
    if (!byId) {
      byId = new Map();
      byType.set(type, byId);
    }

    const entries = byId.get(entry.item_id);
    if (entries) entries.push(entry);
    else byId.set(entry.item_id, [entry]);
  }

  return byType;
}

/** The first entry whose snooze, if any, has not expired. */
function livePreference(
  entries: readonly UserUnsubscribe[] | undefined
): UserUnsubscribe | undefined {
  const now = Date.now();
  return entries?.find(
    (entry) => !entry.snoozed_until || Date.parse(entry.snoozed_until) > now
  );
}

/** The live preference stored for this item, if any. */
function activePreference(
  preferences: MutePreferences,
  item: UserUnsubscribe
): UserUnsubscribe | undefined {
  return livePreference(
    preferences.get(normalizeMuteItemType(item.item_type))?.get(item.item_id)
  );
}

/** Ids of items of this type whose live preference is mentions only. */
export function mentionsOnlyItemIds(
  preferences: MutePreferences,
  itemType: string
): Set<string> {
  const ids = new Set<string>();
  const byId = preferences.get(normalizeMuteItemType(itemType));
  for (const [id, entries] of byId ?? []) {
    if (livePreference(entries)?.mentions_only === true) ids.add(id);
  }
  return ids;
}

/** Fully silenced. A mentions-only item still notifies, so it is not muted. */
export function isMutedItem(
  preferences: MutePreferences,
  item: UserUnsubscribe
): boolean {
  const preference = activePreference(preferences, item);
  return preference !== undefined && !preference.mentions_only;
}

/** Silenced except for messages that @mention the viewer directly. */
export function isMentionsOnlyItem(
  preferences: MutePreferences,
  item: UserUnsubscribe
): boolean {
  return activePreference(preferences, item)?.mentions_only === true;
}

export function entityIsMuted(
  preferences: MutePreferences,
  entity: EntityData
): boolean {
  const item = muteItemForEntity(entity);
  return item !== undefined && isMutedItem(preferences, item);
}

export function entityIsMentionsOnly(
  preferences: MutePreferences,
  entity: EntityData
): boolean {
  const item = muteItemForEntity(entity);
  return item !== undefined && isMentionsOnlyItem(preferences, item);
}

/**
 * Filters out invalid notification types that shouldn't be displayed
 */
export function filterValidNotifications(
  notifications: Notification[] | undefined
): Notification[] {
  if (!notifications) return [];

  return notifications.filter((n) => {
    return (
      n.notification_event_type !== undefined &&
      (ENABLE_DOCUMENT_MENTION_NOTIFICATIONS ||
        n.notification_event_type !== 'document_mention')
    );
  });
}

/** filters out notifications that are marked as done */
export function filterNotDoneNotifications(
  notifications: Notification[]
): Notification[] {
  return notifications.filter((n) => n.state !== 'done');
}

export function extractNotificationSenderIds(
  notifications: UnifiedNotification[],
  maxCount: number = 3,
  reverse = false
): string[] {
  const senderIds = new Set<string>();

  for (const notification of notifications) {
    if (senderIds.size >= maxCount) break;

    if (notification.sender_id) {
      senderIds.add(notification.sender_id);
    }
  }

  const arr = Array.from(senderIds);
  if (reverse) arr.reverse();
  return arr;
}

/**
 * Gets a human-readable action text for a notification based on its type
 * Returns a short verb phrase like "mentioned", "replied", "shared", etc.
 */
export function getNotificationActionText(n: Notification): string {
  const tag = n.notification_metadata.tag as NotificationType;

  return match(tag)
    .with('channel_mention', () => 'mentioned')
    .with('channel_message_send', 'external_chat_message', () => 'sent')
    .with('channel_message_reaction', () => 'reacted')
    .with('channel_message_reply', () => 'replied')
    .with('document_mention', () => 'mentioned')
    .with('mentioned_in_document_comment', () => 'mentioned')
    .with('replied_to_document_comment_thread', () => 'replied')
    .with('initiative_discussion', () => 'commented')
    .with('entity_access_requested', () => 'requested access')
    .with('entity_access_granted', () => 'granted access')
    .with('runtime_access_removed', () => 'removed access')
    .with('commented_on_document', 'crm_discussion', () => 'commented')
    .with('channel_invite', () => 'invited')
    .with('channel_access_requested', () => 'asked to join')
    .with('new_email', () => 'emailed')
    .with('invite_to_team', () => 'invited')
    .with('task_assigned', () => 'assigned')
    .with('ai_response', () => 'responded')
    .with('github_pr_status_changed', () => 'updated')
    .with('github_pr_check_run', () => {
      const meta = n.notification_metadata;
      if (
        meta.tag === 'github_pr_check_run' &&
        meta.content.state === 'failed'
      ) {
        return 'failed';
      }

      return 'completed';
    })
    .with('github_review_requested', () => 'requested')
    .with('github_pr_comment', () => 'commented')
    .with('github_pr_mention', () => 'mentioned')
    .with('github_pr_review', () => 'reviewed')
    .with('call_started', () => 'called')
    .with('reminder', () => 'reminder')
    .with('calendar_event_reminder', () => 'starting soon')
    .with('calendar_event_join_request', () => 'asked to join')
    .with('password_access_requested', () => 'requested access to')
    .with('inbox_reauth_required', () => 'needs reconnection')
    .with('crm_email_sharing_changed', () => 'changed')
    .with('team_member_joined', () => 'joined')
    .with('agent_session_settled', () => 'finished')
    .with('agent_session_waiting_for_input', () => 'asked')
    .with('agent_session_mentioned', () => 'mentioned')
    .with('routine_run_finished', () => {
      const meta = n.notification_metadata;
      return meta.tag === 'routine_run_finished' &&
        meta.content.outcome === 'failed'
        ? 'failed'
        : 'finished';
    })
    .with('agent_sign_in_expiry', () => {
      const meta = n.notification_metadata;
      return meta.tag === 'agent_sign_in_expiry' &&
        meta.content.stage === 'expired'
        ? 'expired'
        : 'expiring';
    })
    .with('computer_setup', () => {
      const meta = n.notification_metadata;
      return meta.tag === 'computer_setup' &&
        meta.content.outcome.kind === 'failed'
        ? 'failed'
        : 'ready';
    })
    .with('ping', () => 'pinged')
    .with('account_manager_notice', () => {
      const meta = n.notification_metadata;
      if (meta.tag !== 'account_manager_notice') return 'has access';
      return match(meta.content.stage)
        .with('approved', () => 'approved')
        .with('claimed', () => 'has access')
        .with('first_used', () => 'started acting')
        .exhaustive(() => 'has access');
    })
    .exhaustive(() => 'notified');
}

export function extractMessageContent(notification: Notification): string {
  const n = notification as UnifiedNotification;
  const meta = n.notification_metadata as KnownNotificationMetadata;

  return match(meta)
    .with(
      {
        tag: P.union(
          'channel_mention',
          'channel_message_send',
          'channel_message_reaction',
          'channel_message_reply'
        ),
      },
      (m) => channelMessagePreview(m.content)
    )
    .with({ tag: 'document_mention' }, (m) => m.content.documentName || '')
    .with({ tag: 'mentioned_in_document_comment' }, (m) => m.content.text || '')
    .with(
      { tag: 'replied_to_document_comment_thread' },
      (m) => m.content.text || ''
    )
    .with({ tag: 'initiative_discussion' }, (m) => m.content.text || '')
    .with(
      { tag: P.union('entity_access_requested', 'entity_access_granted') },
      (m) => `${m.content.accessLevel} access to ${m.content.entityName}`
    )
    .with({ tag: 'runtime_access_removed' }, (m) =>
      stoppedAgentsText(m.content.agents, m.content.runtimeName)
    )
    .with({ tag: 'commented_on_document' }, (m) => m.content.text || '')
    .with({ tag: 'crm_discussion' }, (m) => m.content.text || '')
    .with({ tag: 'new_email' }, (m) => m.content.subject || '')
    .with({ tag: 'task_assigned' }, (m) => m.content.taskName ?? '')
    .with({ tag: 'ai_response' }, (m) => m.content.summary || '')
    .with(
      { tag: P.union('github_pr_status_changed', 'github_review_requested') },
      (m) => m.content.title || m.content.displayName || ''
    )
    .with(
      { tag: 'github_pr_check_run' },
      (m) =>
        m.content.checkName || m.content.title || m.content.displayName || ''
    )
    .with(
      { tag: 'github_pr_comment' },
      (m) =>
        m.content.commentSnippet ||
        m.content.title ||
        m.content.displayName ||
        ''
    )
    .with(
      { tag: 'github_pr_mention' },
      (m) =>
        m.content.textSnippet || m.content.title || m.content.displayName || ''
    )
    .with(
      { tag: 'github_pr_review' },
      (m) =>
        m.content.reviewSnippet ||
        m.content.title ||
        m.content.displayName ||
        ''
    )
    .with(
      { tag: 'external_chat_message' },
      (m) => `New ${providerIdentity(m.content.provider).label} message`
    )
    .with({ tag: 'channel_invite' }, () => '')
    .with({ tag: 'channel_access_requested' }, () => '')
    .with({ tag: 'invite_to_team' }, () => '')
    .with({ tag: 'call_started' }, (m) => m.content.channel_name ?? '')
    .with({ tag: 'reminder' }, (m) => m.content.description)
    .with({ tag: 'calendar_event_reminder' }, (m) => m.content.title || '')
    .with({ tag: 'calendar_event_join_request' }, (m) => m.content.title || '')
    .with({ tag: 'password_access_requested' }, (m) => m.content.itemName)
    .with({ tag: 'inbox_reauth_required' }, (m) => m.content.emailAddress || '')
    .with({ tag: 'crm_email_sharing_changed' }, () => 'Your CRM email sharing')
    .with({ tag: 'team_member_joined' }, (m) => m.content.teamName)
    .with(
      { tag: 'agent_session_settled' },
      (m) => m.content.excerpt || m.content.sessionName
    )
    .with({ tag: 'agent_session_waiting_for_input' }, (m) => m.content.question)
    .with({ tag: 'agent_session_mentioned' }, (m) => m.content.sessionName)
    .with({ tag: 'routine_run_finished' }, (m) => m.content.routineName)
    .with({ tag: 'agent_sign_in_expiry' }, (m) => m.content.computerName)
    .with(
      { tag: 'computer_setup' },
      (m) => m.content.agent?.name ?? m.content.computerName
    )
    .with({ tag: 'ping' }, (m) => m.content.body)
    .with({ tag: 'account_manager_notice' }, (m) =>
      accountManagerNoticeAction(m.content.stage)
    )
    .exhaustive(() => '');
}

/**
 * Checks if a notification or notification stack is unread
 * A notification is unread when its lifecycle state is unseen.
 * A notification stack is unread if ANY notification in the stack is unread
 */
export function isNotificationUnread(
  item: Notification | NotificationStack
): boolean {
  if ('notifications' in item && Array.isArray(item.notifications)) {
    const stack = item as NotificationStack;
    return stack.notifications.some((n) => !notificationIsRead(n));
  }
  return !notificationIsRead(item as Notification);
}
