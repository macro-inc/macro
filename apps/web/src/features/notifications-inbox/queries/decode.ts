import { attentionFeedEntity } from '@queries/attention-feed/attention-feed-entity';
import { mapGraphqlNotification } from '@queries/notification/graphql/map-notification';
import type {
  NotificationInboxClearFieldsFragment,
  NotificationInboxClearStatus,
  NotificationInboxEntryFieldsFragment,
  NotificationInboxRowType,
  NotificationInboxScopeInput,
} from '@service-storage/graphql/generated/graphql';
import { match } from 'ts-pattern';
import type {
  InboxScope,
  NotificationInboxRow,
} from '../context/notifications-inbox-context';
import type { InboxClearState, InboxClearStatus } from '../core/inbox-clear';
import type {
  InboxActor,
  InboxRowAction,
  InboxRowType,
} from '../core/inbox-row';
import type { NotificationInboxGroup } from './notification-inbox-groups';

type WireRow = NotificationInboxEntryFieldsFragment['rows'][number];

/** The server's row types only grow; a newer one shows as a generic row. */
export const toRowType = (
  type: NotificationInboxRowType
): NotificationInboxRow['type'] =>
  match<NotificationInboxRowType, NotificationInboxRow['type']>(type)
    .with('AGENT', () => 'agent' as const)
    .with('EMAIL', () => 'email' as const)
    .with('CHANNEL_MENTION', () => 'channel_mention' as const)
    .with('CHANNEL_MESSAGES', () => 'channel_messages' as const)
    .with('CHANNEL_THREAD', () => 'channel_thread' as const)
    .with('DISCUSSION_MENTION', () => 'discussion_mention' as const)
    .with('DISCUSSION_MESSAGES', () => 'discussion_messages' as const)
    .with('DISCUSSION_THREAD', () => 'discussion_thread' as const)
    .with('TASK', () => 'task' as const)
    .with('PULL_REQUEST', () => 'pull_request' as const)
    .with('CALENDAR_EVENT', () => 'calendar_event' as const)
    .with('CALENDAR_JOIN_REQUEST', () => 'calendar_join_request' as const)
    .with(
      'ACCESS_REQUESTED',
      'PASSWORD_ACCESS_REQUESTED',
      () => 'access_requested' as const
    )
    .with('ACCESS_GRANTED', () => 'access_granted' as const)
    .with('ACCESS_REMOVED', () => 'access_removed' as const)
    .with('TEAM_MEMBER_JOINED', () => 'team_member_joined' as const)
    .with('ACCOUNT_MANAGER_NOTICE', () => 'account_manager_notice' as const)
    .with('CRM_EMAIL_SHARING_CHANGED', () => 'email_sharing_changed' as const)
    .exhaustive(() => 'other' as const);

/** The row types this build knows among `types`; newer ones are dropped. */
const toKnownRowTypes = (
  types: readonly NotificationInboxRowType[]
): InboxRowType[] =>
  types.flatMap((type) => {
    const known = toRowType(type);
    return known === 'other' ? [] : [known];
  });

/** An actor kind this build doesn't know names no author. */
const toActor = (actor: WireRow['actor']): InboxActor | undefined => {
  if (!actor) return undefined;
  return match(actor.kind)
    .returnType<InboxActor>()
    .with('USER', () =>
      actor.principalId
        ? { kind: 'user', id: actor.principalId }
        : { kind: 'other' }
    )
    .with('AGENT', () => ({ kind: 'agent', name: actor.name ?? undefined }))
    .with('MACRO', () => ({ kind: 'macro' }))
    .exhaustive(() => ({ kind: 'other' }));
};

/**
 * The actions this build can offer. An unknown kind, or one missing the
 * target or url it acts on, is skipped.
 */
const toActions = (actions: WireRow['actions']): InboxRowAction[] =>
  actions.flatMap(({ kind, targetId, url }) =>
    match(kind)
      .returnType<InboxRowAction[]>()
      .with('OPEN', () => [{ kind: 'open' }])
      .with('ANSWER', () => [{ kind: 'answer' }])
      .with('REVIEW', () => (url ? [{ kind: 'review', url }] : []))
      .with('APPROVE', () => (targetId ? [{ kind: 'approve', targetId }] : []))
      .with('DENY', () => (targetId ? [{ kind: 'deny', targetId }] : []))
      .with('ACCEPT', () => (targetId ? [{ kind: 'accept', targetId }] : []))
      .with('DECLINE', () => (targetId ? [{ kind: 'decline', targetId }] : []))
      .exhaustive(() => [])
  );

const toGraphqlRowTypes = (type: InboxRowType): NotificationInboxRowType[] => {
  // The UI groups ordinary and Passwords access requests under one filter.
  if (type === 'access_requested')
    return ['ACCESS_REQUESTED', 'PASSWORD_ACCESS_REQUESTED'];
  return [
    match(type)
      .with('team_member_joined', () => 'TEAM_MEMBER_JOINED' as const)
      .with('account_manager_notice', () => 'ACCOUNT_MANAGER_NOTICE' as const)
      .with('agent', () => 'AGENT' as const)
      // Also listed as email, so an older server is never sent its own kind.
      .with('email', 'email_sharing_changed', () => 'EMAIL' as const)
      .with('channel_mention', () => 'CHANNEL_MENTION' as const)
      .with('channel_messages', () => 'CHANNEL_MESSAGES' as const)
      .with('channel_thread', () => 'CHANNEL_THREAD' as const)
      .with('discussion_mention', () => 'DISCUSSION_MENTION' as const)
      .with('discussion_messages', () => 'DISCUSSION_MESSAGES' as const)
      .with('discussion_thread', () => 'DISCUSSION_THREAD' as const)
      .with('task', () => 'TASK' as const)
      .with('pull_request', () => 'PULL_REQUEST' as const)
      .with('calendar_event', () => 'CALENDAR_EVENT' as const)
      .with('calendar_join_request', () => 'CALENDAR_JOIN_REQUEST' as const)
      .with('access_granted', () => 'ACCESS_GRANTED' as const)
      .with('access_removed', () => 'ACCESS_REMOVED' as const)
      .exhaustive(() => {
        throw new Error(`Unknown inbox row type: ${type}`);
      }),
  ];
};

/**
 * Select all uses the unfiltered scope, including newer server kinds. Explicit
 * selections name their kinds; the source pauses reads for an empty selection.
 */
export function encodeInboxScope(
  scope: InboxScope
): NotificationInboxScopeInput {
  const rowTypes = scope.allKinds
    ? []
    : [...new Set(scope.rowTypes.flatMap(toGraphqlRowTypes))];
  return scope.unreadOnly ? { rowTypes, unreadOnly: true } : { rowTypes };
}

/**
 * Encode what a clear takes. A clear always names its kinds: the server has
 * no "every kind" for one, so an empty scope clears nothing.
 */
export function encodeClearScope(
  scope: InboxScope
): NotificationInboxScopeInput {
  const rowTypes = [...new Set(scope.rowTypes.flatMap(toGraphqlRowTypes))];
  return scope.unreadOnly ? { rowTypes, unreadOnly: true } : { rowTypes };
}

/** A status a newer server adds reads as a clear still at work. */
const toClearStatus = (
  status: NotificationInboxClearStatus
): InboxClearStatus =>
  match<NotificationInboxClearStatus, InboxClearStatus>(status)
    .with('APPLYING', () => 'applying')
    .with('DONE', () => 'done')
    .with('UNDOING', () => 'undoing')
    .with('UNDONE', () => 'undone')
    .with('FAILED', () => 'failed')
    .exhaustive(() => 'applying');

/**
 * Read a clear as the server stores it. Kinds this build doesn't know are
 * left out of what it hides here; the server still clears them.
 */
export function toInboxClear(
  clear: NotificationInboxClearFieldsFragment
): InboxClearState {
  return {
    id: clear.clearId,
    status: toClearStatus(clear.status),
    takes: {
      rowTypes: toKnownRowTypes(clear.rowTypes),
      unreadOnly: clear.unreadOnly,
      ...(clear.since ? { since: Date.parse(clear.since) } : {}),
    },
    asOf: Date.parse(clear.asOf),
    rows: clear.rowCount,
    revision: clear.revision,
  };
}

/**
 * Project one inbox entry into rows, as plain data the source reconciles
 * into its store. An entity the app does not list, or an entry without a
 * valid place, is dropped.
 */
export function toInboxGroup(
  entry: NotificationInboxEntryFieldsFragment
): NotificationInboxGroup | null {
  const sortAt = Date.parse(entry.sortAt);
  if (Number.isNaN(sortAt)) return null;
  // Mapping resolves the row's floors, so it runs only for a row kept.
  const entity = attentionFeedEntity(entry.entity);
  if (!entity) return null;
  return {
    groupId: entry.groupId,
    sortAt,
    rows: entry.rows.flatMap((row) => {
      const latestAt = Date.parse(row.latestAt);
      if (Number.isNaN(latestAt)) return [];
      const decoded: NotificationInboxRow = {
        id: row.id,
        type: toRowType(row.rowType),
        alsoListedAs: toKnownRowTypes(row.alsoListedAs),
        threadId: row.threadId ?? undefined,
        revision: row.revision,
        latestAt,
        actor: toActor(row.actor),
        actions: toActions(row.actions),
        unseen: row.unseen,
        count: row.count,
        content: {
          entity,
          notifications: row.notifications.map(mapGraphqlNotification),
        },
      };
      return [decoded];
    }),
  };
}
