import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import type { UnifiedNotification } from '@notifications/types';
import type {
  InboxDoneResult,
  InboxFeedSource,
  NotificationInboxRow,
} from '../context/notifications-inbox-context';
import type { InboxClear } from '../core/inbox-filters';
import { traceInboxClear, traceInboxRows } from './inbox-telemetry';

/** What the inbox list shows. */
export type InboxListView =
  | { t: 'loading' }
  | { t: 'error' }
  | { t: 'empty' }
  | {
      t: 'ready';
      rows: readonly NotificationInboxRow[];
      hasMore: boolean;
      loadingMore: boolean;
      /** A refresh failed while earlier rows stay on screen. */
      stale: boolean;
    };

/** How completed and failed dones are announced and reversed. */
export type InboxDoneNotices = {
  /**
   * Put a done on the app's undo stack; the handle's `undo` reverses it and
   * the entry's `onUndone` runs however it was undone.
   */
  pushUndo: (entry: {
    label: string;
    undo: () => Promise<void>;
    onUndone: () => void;
  }) => { undo: () => Promise<void>; dispose: () => void };
  /** Announce a completed done with an Undo action; returns its dismissal. */
  announceDone: (count: number, undo: () => Promise<void>) => () => void;
  /**
   * Announce a clear of `count` rows, with an Undo action when it took any or
   * is still running (`complete` false: `count` is so far); returns its
   * dismissal.
   */
  announceCleared: (
    count: number,
    undo: () => Promise<void>,
    complete?: boolean
  ) => () => void;
  announceFailure: (message: string) => void;
};

type OfferUndoOptions = {
  announce?: InboxDoneNotices['announceDone'];
  label?: string;
  onUndo?: () => void;
};

/**
 * The inbox list's state and actions over one feed, showing the rows
 * `include` admits. Loaded rows stay on screen through a failed refresh,
 * and an empty page that has more to load is still ready so the view keeps
 * paging.
 */
export function createInboxList(
  feed: InboxFeedSource,
  notices: InboxDoneNotices
) {
  const view = (): InboxListView => {
    const loaded = feed.rows();
    const error = feed.error();
    if (loaded === undefined) {
      return error ? { t: 'error' } : { t: 'loading' };
    }
    const rows = loaded;
    if (rows.length === 0 && !feed.hasMore()) {
      return error ? { t: 'error' } : { t: 'empty' };
    }
    return {
      t: 'ready',
      rows,
      hasMore: feed.hasMore(),
      loadingMore: feed.isLoadingMore(),
      stale: error !== undefined,
    };
  };

  /**
   * Put a done on the undo stack and announce it as its rows leave, before
   * the server answers. Its Undo takes the notice down at once, calls
   * `onUndo`, and waits for the done to land; a failed done leaves nothing to
   * reverse. Returns a function that takes both back.
   */
  const offerUndo = (
    rows: readonly NotificationInboxRow[],
    count: number,
    result: Promise<InboxDoneResult>,
    {
      announce = notices.announceDone,
      label = t('notificationsInbox.markDone'),
      onUndo,
    }: OfferUndoOptions = {}
  ) => {
    let dismiss = () => {};
    const handle = notices.pushUndo({
      label,
      undo: async () => {
        dismiss();
        onUndo?.();
        let done: InboxDoneResult;
        try {
          done = await result;
        } catch {
          return;
        }
        try {
          await traceInboxRows('notifications_inbox.row_undo', rows, () =>
            done.undo()
          );
        } catch (error) {
          notices.announceFailure(t('notificationsInbox.undoFailed'));
          throw error;
        }
      },
      onUndone: () => dismiss(),
    });
    dismiss = announce(count, handle.undo);
    return () => {
      handle.dispose();
      dismiss();
    };
  };

  const markDone = async (rows: readonly NotificationInboxRow[]) => {
    if (rows.length === 0) return;
    const result = traceInboxRows('notifications_inbox.row_done', rows, () =>
      feed.markDone(rows)
    );
    const withdraw = offerUndo(rows, rows.length, result);
    try {
      await result;
    } catch {
      withdraw();
      notices.announceFailure(
        t('notificationsInbox.markDoneFailed', { count: rows.length })
      );
    }
  };

  /** Complete one notification of a stack, leaving the rest of it. */
  const markNotificationDone = async (
    row: NotificationInboxRow,
    notification: UnifiedNotification
  ) => {
    const result = traceInboxRows(
      'notifications_inbox.notification_done',
      [row],
      (span) => {
        span.setAttr('notification.id', notification.id);
        return feed.markNotificationDone(row, notification);
      }
    );
    const withdraw = offerUndo([row], 1, result);
    try {
      await result;
    } catch {
      withdraw();
      notices.announceFailure(
        t('notificationsInbox.markDoneFailed', { count: 1 })
      );
    }
  };

  /**
   * Clear the whole inbox of what `clear` takes; `onUndo` runs as the clear's
   * undo starts, from its notice or the undo stack.
   */
  const clear = async (request: InboxClear, onUndo?: () => void) => {
    let result: Awaited<ReturnType<InboxFeedSource['clear']>>;
    try {
      result = await traceInboxClear(request, () => feed.clear(request));
    } catch {
      notices.announceFailure(t('notificationsInbox.clearFailed'));
      return;
    }
    if (result.count === 0 && result.complete) {
      notices.announceCleared(0, result.undo);
      return;
    }
    offerUndo([], result.count, Promise.resolve(result), {
      announce: (count, undo) => {
        let dismiss = notices.announceCleared(count, undo, result.complete);
        // A clear still at work on the server is announced again when it
        // ends, with its final count.
        const announceEnd = async (finished: Promise<number | undefined>) => {
          const total = await finished;
          if (total === undefined) return;
          dismiss();
          dismiss = notices.announceCleared(total, undo, true);
        };
        if (result.finished) {
          fireAndForget(announceEnd(result.finished), 'notifications-inbox');
        }
        return () => dismiss();
      },
      label: t('notificationsInbox.clear'),
      onUndo,
    });
  };

  return {
    view,
    clear,
    markDone,
    markNotificationDone,
    loadMore: feed.loadMore,
    refresh: feed.refresh,
  };
}
