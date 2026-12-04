import type { EmailMessage } from '@app/features/email-message/core/email-message';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { useMessageReadVisibility } from '@notifications/components/MessageReadVisibility';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
} from 'solid-js';

// As a channel message's: a stale refetch can bring notifications back.
const MAX_NOTIFICATION_MARKS = 3;

export type ArrivalReads = ReturnType<typeof createArrivalReads>;

/**
 * Reads for mail that arrives while the thread is open, shared by its cards
 * so arrivals on screen together mark once. `pending` changes whenever more
 * is left to read, so a card already on screen is observed again, as for a
 * notification that lands after its message.
 */
export function createArrivalReads(options: {
  threadId: Accessor<string | undefined>;
  arrivals: Accessor<readonly EmailMessage[]>;
  unseenNotificationIds: Accessor<readonly string[]>;
  markThreadSeen: () => boolean;
  markNotificationsRead: () => Promise<void>;
}) {
  // Each arrival is marked once, and only if it came in unread: one that
  // turns unread later was marked so by the reader. Message ids are unique
  // across threads, so these outlive a switch to another thread.
  const cameUnread = new Map<string, boolean>();
  const marked = new Set<string>();
  let attemptedNotifications = '';
  let notificationMarks = 0;
  let generation = 0;
  const [marking, setMarking] = createSignal(false);

  const unread = createMemo(() =>
    options
      .arrivals()
      .filter((message) => {
        if (!cameUnread.has(message.db_id)) {
          cameUnread.set(message.db_id, message.is_read === false);
        }
        return message.is_read === false && cameUnread.get(message.db_id);
      })
      .map((message) => message.db_id)
  );
  const notifications = createMemo(() =>
    [...options.unseenNotificationIds()].sort().join(' ')
  );
  // Empty while notifications are being written, so a card still on screen
  // is observed again once the write settles.
  const pending = createMemo(() => {
    const unreadIds = [...unread()].sort().join(' ');
    if ((!unreadIds && !notifications()) || marking()) return '';
    return `${unreadIds}|${notifications()}`;
  });

  // A write for the last thread doesn't hold back the next one's.
  createEffect(
    on(
      options.threadId,
      () => {
        generation += 1;
        setMarking(false);
      },
      { defer: true }
    )
  );

  /** The card of arrival `id`, which came in unread, is on screen. */
  const seen = (id: string) => {
    const threadId = options.threadId();
    if (!threadId) return;
    const fresh = unread().filter((unreadId) => !marked.has(unreadId));
    // Only the arrival's own card marks the thread: one already read that is
    // still on screen doesn't read mail landing below it.
    const markThread = fresh.includes(id);
    const notificationIds = notifications();
    if (notificationIds !== attemptedNotifications) {
      attemptedNotifications = notificationIds;
      notificationMarks = 0;
    }
    // The notification feed may not be loaded in this view: a thread mark
    // also writes the thread's notifications, as opening the thread does.
    // They are the thread's, not a message's, so they wait while an arrival
    // is still to be seen.
    const markNotifications =
      !marking() &&
      (markThread ||
        (fresh.length === 0 &&
          !!notificationIds &&
          notificationMarks < MAX_NOTIFICATION_MARKS));
    if (!markThread && !markNotifications) return;

    for (const id of fresh) marked.add(id);
    if (markNotifications) {
      notificationMarks += 1;
      setMarking(true);
    }
    const markedRead = markThread && options.markThreadSeen();
    const run = generation;
    fireAndForget(
      Telemetry.span('email.arrival_seen', async (span) => {
        span.setAttr('email.thread_id', threadId);
        span.setAttr('notification.read_trigger', 'visible');
        span.setAttr('email.marked_read', markedRead);
        span.setAttr('notification.marked', markNotifications);
        if (!markNotifications) return;
        try {
          await options.markNotificationsRead();
        } finally {
          if (run === generation) setMarking(false);
        }
      }),
      'email-arrival-seen'
    );
  };

  return { pending, seen };
}

/**
 * Mail that arrives unread while the thread is open is read once its card is
 * on screen, as an open channel reads a message that lands in view: in a
 * foreground tab, inside the thread's scroll area, not in a pane an agent
 * opened. Mail the thread opened with keeps what opening it did.
 */
export function useArrivalSeen(
  reads: ArrivalReads,
  card: {
    id: Accessor<string>;
    element: Accessor<HTMLElement | undefined>;
    arrived: Accessor<boolean>;
    /** Unread as the card first showed: marking it read clears `is_read`,
     *  and its notification can still land later. */
    cameUnread: boolean;
  }
) {
  const visible = useMessageReadVisibility(card.element, () =>
    card.arrived() && card.cameUnread ? reads.pending() : ''
  );
  createEffect(
    on(visible, (isVisible) => {
      if (isVisible) reads.seen(card.id());
    })
  );
}
