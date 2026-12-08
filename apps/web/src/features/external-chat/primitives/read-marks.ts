import { makeEventListener } from '@solid-primitives/event-listener';
import { type Accessor, createEffect, on, untrack } from 'solid-js';

/**
 * When an open chat marks itself read: at its bottom, as rows arrive (the
 * caller calls the returned `markRead`) or the window shows, and only while
 * its pane is on screen (`usePaneShown`). A chat in a background desktop tab
 * leaves new messages unread, and marks them read when its tab shows again
 * at the bottom.
 */
export function createChatReadMarks(options: {
  shown: Accessor<boolean>;
  atBottom: () => boolean;
  markRead: () => void;
}): () => void {
  const markRead = () => {
    if (untrack(options.shown)) options.markRead();
  };
  makeEventListener(document, 'visibilitychange', () => {
    if (options.atBottom()) markRead();
  });
  createEffect(
    on(
      options.shown,
      (shown) => {
        if (shown && options.atBottom()) options.markRead();
      },
      { defer: true }
    )
  );
  return markRead;
}
