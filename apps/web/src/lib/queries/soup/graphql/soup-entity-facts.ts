import type {
  AgentSessionEntity,
  CalendarEventEntity,
  CallEntity,
  ChannelEntity,
  ChannelThreadEntity,
  ChatEntity,
  CrmCompanyEntity,
  CrmContactEntity,
  DatabaseEntity,
  DocumentEntity,
  EmailEntity,
  ForeignEntity,
  FormEntity,
  HarnessEntity,
  InitiativeEntity,
  Notification,
  ProjectEntity,
  TeamEntity,
} from '@entity';
import type { SoupAttachment } from '@service-storage/generated/schemas';
import { resolveNotifiedAt } from '../normalized-cache/notified-floor';
import { resolveOwnTouch } from '../normalized-cache/own-touch';

/** Every entity a Soup record maps to (`graphqlSoupEntity`). */
export type GraphqlSoupEntity =
  | AgentSessionEntity
  | DocumentEntity
  | ChatEntity
  | ProjectEntity
  | InitiativeEntity
  | EmailEntity
  | ChannelEntity
  | ChannelThreadEntity
  | CallEntity
  | CrmCompanyEntity
  | CrmContactEntity
  | CalendarEventEntity
  | DatabaseEntity
  | FormEntity
  | ForeignEntity
  | HarnessEntity
  | TeamEntity;

/**
 * The email soup query encodes "no sort timestamp" — e.g. a never-viewed thread
 * under the `viewed_at` sort — as the Unix epoch. Map it to `undefined` so each
 * soup view's sort and the row date fall back to their own column
 * (`updatedAt`/`createdAt`/`viewedAt`) instead of pinning the thread to 1970.
 */
export function normalizeSentinelTs(
  ts: string | null | undefined
): string | undefined {
  if (!ts) return undefined;
  return Date.parse(ts) > 0 ? ts : undefined;
}

export function isCalendarAttachment(
  attachment: Pick<SoupAttachment, 'mimeType' | 'filename'>
): boolean {
  return (
    attachment.mimeType === 'text/calendar' ||
    attachment.filename?.toLowerCase().endsWith('.ics') === true
  );
}

/** The latest delivery of an event's reminders or join requests. */
export function calendarReminderTimestamp(
  notifications: readonly Notification[] | null | undefined
): string | undefined {
  let latest: string | undefined;
  let latestMs = -Infinity;
  const include = (timestamp: string | null | undefined) => {
    const ms = timestamp ? Date.parse(timestamp) : NaN;
    if (ms > latestMs) {
      latest = timestamp ?? undefined;
      latestMs = ms;
    }
  };

  for (const notification of notifications ?? []) {
    if (
      !notification.deleted_at &&
      (notification.notification_metadata.tag === 'calendar_event_reminder' ||
        notification.notification_metadata.tag ===
          'calendar_event_join_request')
    ) {
      include(notification.created_at);
    }
  }
  return latest;
}

/**
 * The facts every Soup entity carries beside its own fields, applied after
 * its kind is mapped.
 */
export function finishSoupEntity<T extends GraphqlSoupEntity>(
  entity: T,
  facts: {
    serverTouchedAt: string | null | undefined;
    serverNotifiedAt: string | null | undefined;
    isFavorited: boolean | undefined;
    notifications: Notification[] | null | undefined;
  }
): T {
  // Only touched_by_me pages carry the field, and the Recent feed's client
  // sort reads it off the entity. Resolved through the own-touch floor so a
  // touched refetch that outran the activity consumer can't move a
  // freshly-touched row back down.
  const touchedAt = resolveOwnTouch(entity.id, facts.serverTouchedAt ?? null);
  const touched = touchedAt ? { ...entity, touchedAt } : entity;
  // Calendar sync can update old events long after their reminders fired.
  // Without the server's notified_at sort, the caller passes the attached
  // reminder's delivery time rather than that metadata update. The explicit
  // server stamp and newer websocket floor still take priority.
  const notifiedAt = resolveNotifiedAt(entity.id, facts.serverNotifiedAt);
  const notified = notifiedAt ? { ...touched, notifiedAt } : touched;
  const finished = { ...notified, isFavorited: facts.isFavorited };
  return (
    Array.isArray(facts.notifications)
      ? { ...finished, notifications: facts.notifications }
      : finished
  ) as T;
}
