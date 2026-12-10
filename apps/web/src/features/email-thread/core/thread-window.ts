export type NavDirection = 'prev' | 'next';

/**
 * The order an open thread lists its messages in, chosen in Settings → Email:
 * oldest first (the default) or newest first. Everything else about the
 * thread, such as which messages hide, stays in time order.
 */
export type EmailThreadOrder = 'oldest' | 'newest';

/** A saved value this build doesn't know reads as the default, oldest first. */
export function parseEmailThreadOrder(value: unknown): EmailThreadOrder {
  return value === 'newest' ? 'newest' : 'oldest';
}

/** `messages`, oldest first, in the order the thread shows them. */
export function shownMessageOrder<T>(
  messages: readonly T[],
  order: EmailThreadOrder
): T[] {
  return order === 'newest' ? [...messages].reverse() : [...messages];
}

export type OpenTargetMessage = {
  db_id?: string | null;
  is_read: boolean;
};

export function isUnreadMessage(message: OpenTargetMessage): boolean {
  return !message.is_read;
}

/** Index of the newest of `messages` the open thread opened with, or -1. */
export function lastOpenedIndex(
  messages: readonly { db_id?: string | null }[],
  opened: readonly string[]
): number {
  for (let index = messages.length - 1; index >= 0; index--) {
    const id = messages[index]?.db_id;
    if (id && opened.includes(id)) return index;
  }
  return -1;
}

/**
 * How many messages, oldest first, the open thread was laid out with: up to
 * and including the newest message it opened with that is still there. Mail
 * that arrives while it is open, and replies sent from it, come after these
 * and never fold what the reader already sees. A thread that opened with no
 * messages is laid out as a fresh open; one whose opened messages are all
 * gone holds only mail that arrived later.
 */
export function openedThreadLength(
  messages: readonly { db_id?: string | null }[],
  opened: readonly string[] | undefined
): number {
  if (!opened?.length) return messages.length;
  return lastOpenedIndex(messages, opened) + 1;
}

/**
 * Of the messages the thread opened with, the oldest, penultimate, and newest
 * stay visible; the rest hide when there are more than 3. Messages after
 * `openedLength` arrived while it was open and always show.
 */
export function isTruncatedMiddleMessage(
  chronologicalIndex: number,
  openedLength: number
): boolean {
  return (
    openedLength > 3 &&
    chronologicalIndex > 0 &&
    chronologicalIndex < openedLength - 2
  );
}

export function truncatedMiddleCount(openedLength: number): number {
  return openedLength > 3 ? openedLength - 3 : 0;
}
