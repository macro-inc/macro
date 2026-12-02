export type NavDirection = 'prev' | 'next';

export type OpenTargetMessage = {
  db_id?: string | null;
  is_read: boolean;
};

export function isUnreadMessage(message: OpenTargetMessage): boolean {
  return !message.is_read;
}

/**
 * How many messages, oldest first, the open thread was laid out with: up to
 * and including its newest message when it opened. Mail that arrives while it
 * is open, and replies sent from it, come after these and never fold what the
 * reader already sees.
 */
export function openedThreadLength(
  messages: readonly { db_id?: string | null }[],
  openedNewestId: string | undefined
): number {
  if (!openedNewestId) return messages.length;
  const index = messages.findIndex(
    (message) => message.db_id === openedNewestId
  );
  return index < 0 ? messages.length : index + 1;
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
