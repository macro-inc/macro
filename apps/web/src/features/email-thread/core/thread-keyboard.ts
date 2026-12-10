export interface EmailThreadKeyboardHandlers {
  activate: () => boolean;
  cancel: () => boolean;
  replyToFocusedMessage: () => boolean;
  forwardFocusedMessage: () => boolean;
  /** Gates the sender actions, which have no target when every message is
   *  from the viewer. */
  canActOnSender: () => boolean;
  blockSender: () => boolean;
  markDone: () => boolean;
  /** Gates Mark done: false on a done thread, unless a reply sent from it
   *  marked it done and Mark done moves on to the next email. */
  canMarkDone: () => boolean;
  markNotDone: () => boolean;
  /** Gates which of Mark done / Mark as not done is active. */
  isThreadDone: () => boolean;
  /** Whether the done state can be reversed at all — false for threads that
   *  are structurally done (no inbound message), where Mark as not done is a
   *  no-op. */
  canMarkNotDone: () => boolean;
  markUnread: () => boolean;
  markRead: () => boolean;
  /** Gates which of Mark as unread / Mark as read is active. */
  isThreadMarkedUnread: () => boolean;
  markSenderSignal: () => boolean;
  markSenderNoise: () => boolean;
  /** Arrows and P/N; only an arrow stops in an open reply. */
  navigateToPreviousMessage: (event?: KeyboardEvent) => boolean;
  navigateToNextMessage: (event?: KeyboardEvent) => boolean;
  /** Space and Shift+Space: page the thread down or up, like a browser page. */
  pageDown: (event?: KeyboardEvent) => boolean;
  pageUp: (event?: KeyboardEvent) => boolean;
  /** Expands the focused message, or collapses it if already expanded. */
  expandFocusedMessage: () => boolean;
  expandAllMessages: () => boolean;
  /** Opens a new calendar event prefilled from the thread, where the host can. */
  createEvent?: () => boolean;
  /** Gates `createEvent`, e.g. while the calendar is unavailable. */
  canCreateEvent?: () => boolean;
}
