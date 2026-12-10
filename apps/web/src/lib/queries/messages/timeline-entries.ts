import { compareTimelinePositions } from '@core/util/message-timeline';
import type {
  MessageCursor,
  MessageListItem,
  MessageTimelineEntry,
  MessageTimelinePage,
} from '@service-storage/messages';
import { match } from 'ts-pattern';

type KeyedEntry =
  | { type: 'message'; message: { id: string } }
  | { type: 'call'; message: { id: string } }
  | { type: 'activity'; activity: { id: string } };

/** Row identity; activity ids live in their own namespace. */
export function timelineEntryKey(entry: KeyedEntry): string {
  return match(entry)
    .with({ type: 'message' }, { type: 'call' }, ({ message }) => message.id)
    .with({ type: 'activity' }, ({ activity }) => `activity:${activity.id}`)
    .exhaustive((unknown) => JSON.stringify(unknown));
}

function timelineEntryPosition(entry: MessageTimelineEntry) {
  return match(entry)
    .with({ type: 'message' }, { type: 'call' }, ({ message }) => ({
      id: message.id,
      createdAt: message.created_at,
    }))
    .with({ type: 'activity' }, ({ activity }) => ({
      id: activity.id,
      createdAt: activity.occurred_at,
    }))
    .exhaustive(() => ({ id: '', createdAt: '' }));
}

/** Message-only projections for thread operations and document annotations. */
export function timelineMessages(
  page: Pick<MessageTimelinePage, 'entries'>
): MessageListItem[] {
  return page.entries.flatMap((entry) =>
    entry.type === 'activity' ? [] : [entry.message]
  );
}

/** Whether `rootId` is already present in the loaded timeline pages. */
export function hasTimelineRoot(
  pages: readonly Pick<MessageTimelinePage, 'entries'>[] | undefined,
  rootId: string
): boolean {
  return (
    pages?.some((page) =>
      timelineMessages(page).some((message) => message.id === rootId)
    ) ?? false
  );
}

/**
 * Resolve a non-legacy message link directly from already loaded root items
 * (either as a root message or a reply in a root's preview), falling back to
 * the root when a preview reply is tombstoned.
 */
export function resolveMessageLinkInThreads(
  threads: readonly MessageListItem[] | undefined,
  targetId: string | null | undefined
): { rootId: string; messageId: string } | undefined {
  if (!targetId || /^\d+$/.test(targetId) || !threads) return undefined;
  for (const thread of threads) {
    if (thread.id === targetId) {
      return { rootId: thread.id, messageId: thread.id };
    }
    const reply = thread.thread.preview.find((item) => item.id === targetId);
    if (reply) {
      return {
        rootId: thread.id,
        messageId: reply.deleted_at ? thread.id : reply.id,
      };
    }
  }
  return undefined;
}

/**
 * Resolve a non-legacy message link directly from already loaded timeline pages
 * (either as a root message or a reply in a root's preview), falling back to
 * the root when a preview reply is tombstoned.
 */
export function resolveTimelineMessageLink(
  pages: readonly Pick<MessageTimelinePage, 'entries'>[] | undefined,
  targetId: string | null | undefined
): { rootId: string; messageId: string } | undefined {
  if (!targetId || /^\d+$/.test(targetId) || !pages) return undefined;
  for (const page of pages) {
    const resolved = resolveMessageLinkInThreads(
      timelineMessages(page),
      targetId
    );
    if (resolved) return resolved;
  }
  return undefined;
}

/** Pick `messageId` only once its root is loaded and confirmed unanchored. */
export function resolveUnanchoredDiscussionTarget(
  threads: readonly MessageListItem[] | undefined,
  rootId: string | null,
  messageId: string | null
): string | null {
  if (!threads || !rootId) return null;
  const root = threads.find((thread) => thread.id === rootId);
  return root?.state.anchor === null ? messageId : null;
}

/** Merge entries newest-first, deduplicated by key; incoming entries win. */
export function reconcileTimelineEntries(
  existing: MessageTimelineEntry[],
  incoming: MessageTimelineEntry[]
): MessageTimelineEntry[] {
  const entries = new Map(
    [...existing, ...incoming].map((entry) => [timelineEntryKey(entry), entry])
  );
  return [...entries.values()].sort((left, right) =>
    compareTimelinePositions(
      timelineEntryPosition(right),
      timelineEntryPosition(left)
    )
  );
}

function cursorPosition(cursor: MessageCursor) {
  return { id: cursor.id, createdAt: cursor.created_at };
}

/** The loaded page whose bounds contain the entry, or -1 outside the loaded span. */
export function pageIndexForEntry(
  pages: MessageTimelinePage[],
  entry: MessageTimelineEntry
) {
  const position = timelineEntryPosition(entry);
  if (
    !pages.length ||
    (pages[0].previous_cursor &&
      compareTimelinePositions(
        position,
        cursorPosition(pages[0].previous_cursor)
      ) > 0)
  )
    return -1;
  return pages.findIndex(
    (page) =>
      !page.next_cursor ||
      compareTimelinePositions(position, cursorPosition(page.next_cursor)) >= 0
  );
}
