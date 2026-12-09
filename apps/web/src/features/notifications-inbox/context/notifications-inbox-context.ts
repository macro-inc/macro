import type { SoupEntityActionItem } from '@app/features/soup/createSoupEntityActions';
import type { EntityData } from '@entity';
import type { UnifiedNotification } from '@notifications/types';
import { type Accessor, createContext, useContext } from 'solid-js';
import type { InboxClear } from '../core/inbox-filters';
import type { InboxRow, InboxRowType } from '../core/inbox-row';

/**
 * What one inbox row presents, as plain data the feed's store reconciles by
 * row id. `rowEntity` gives the entity a row opens, with its notifications.
 */
export type InboxRowContent = {
  /** The entity the row is filed under. */
  entity: EntityData;
  /** The row's notifications, newest first; the first names the row. */
  notifications: UnifiedNotification[];
};

export type NotificationInboxRow = InboxRow<InboxRowContent>;

/** Which rows a feed shows; with no row types it shows and reads nothing. */
export type InboxScope = {
  rowTypes: readonly InboxRowType[];
  /** No category selection: include kinds this client does not yet know. */
  allKinds?: boolean;
  /**
   * Only unread rows. The server filters, so pages and live changes cover
   * unread rows alone.
   */
  unreadOnly?: boolean;
};

/** A completed done, which the caller can reverse once. */
export type InboxDoneResult = { undo: () => Promise<void> };

/**
 * A clear: how many rows it took, and its reversal. The server works through
 * a clear on its own; one that didn't finish before the reply carries on
 * there, `count` is so far, and `finished` resolves when it ends: to the
 * final count, or undefined when it was undone or stopped instead.
 */
export type InboxClearResult = InboxDoneResult & {
  count: number;
  complete: boolean;
  finished?: Promise<number | undefined>;
};

/** One live inbox feed for a scope. */
export type InboxFeedSource = {
  /**
   * The loaded rows, newest first, without rows hidden as done. Undefined
   * until the first page is available; [] is a loaded empty inbox.
   */
  rows: Accessor<readonly NotificationInboxRow[] | undefined>;
  /** The first page is loading. */
  isLoading: Accessor<boolean>;
  /** The last read failed; may coexist with rows already loaded. */
  error: Accessor<Error | undefined>;
  hasMore: Accessor<boolean>;
  isLoadingMore: Accessor<boolean>;
  loadMore: () => Promise<void>;
  refresh: () => Promise<void>;
  /**
   * Hide rows now and complete them. Rejects, showing the rows again, when
   * the done fails; resolves to the undo otherwise.
   */
  markDone: (rows: readonly NotificationInboxRow[]) => Promise<InboxDoneResult>;
  /**
   * Hide one notification of a stack now and complete it, with the hidden
   * ones about the same message. Rejects, showing it again, when the done
   * fails; resolves to the undo otherwise.
   */
  markNotificationDone: (
    row: NotificationInboxRow,
    notification: UnifiedNotification
  ) => Promise<InboxDoneResult>;
  /**
   * Clear the whole inbox of the rows `clear` takes, loaded or not, hiding
   * them at once. The clear is the server's: it finishes without this tab,
   * and its undo stops it if it is still at work. Rejects, showing the rows
   * again, when it could not be started.
   */
  clear: (clear: InboxClear) => Promise<InboxClearResult>;
  /**
   * Read rows as seen now and mark them seen, hidden notifications included;
   * they read as unseen again when that fails. `showSeen: false` only sends
   * the write, for rows the server keeps unseen after it: an email row stays
   * unread while its mail does.
   */
  markSeen: (
    rows: readonly NotificationInboxRow[],
    options?: { showSeen?: boolean }
  ) => Promise<void>;
};

/** A pending request to access an entity the viewer can share. */
export type AccessRequest = {
  kind: 'access_request';
  entityType: string;
  entityId: string;
  requestId: string;
  revision: number;
  /** What approving grants: the level asked for. */
  level: 'view' | 'comment' | 'edit';
};

/** A request to join a calendar event the viewer shared. */
export type JoinRequest = {
  kind: 'join_request';
  requestId: string;
  eventId: string;
};

/** A request a row's answers resolve. */
export type InboxRequest = AccessRequest | JoinRequest;

/** How row answers reach the server; each rejects when it fails. */
export type InboxRequests = {
  resolveAccessRequest: (
    request: AccessRequest,
    approve: boolean
  ) => Promise<void>;
  answerJoinRequest: (request: JoinRequest, accept: boolean) => Promise<void>;
};

/**
 * What a row's menu needs from the app beyond the inbox's own actions, for
 * the item the row is filed under.
 */
export type InboxRowMenu = {
  /** Another desktop split fits beside the open ones. */
  canAppendSplit: () => boolean;
  /** A split already shows the item, so a new one would repeat it. */
  isOpenInSplit: () => boolean;
  /** Desktop tabs are on. */
  canOpenInNewTab: () => boolean;
  /** The notification points somewhere a link can reach. */
  hasLink: (notification: UnifiedNotification) => boolean;
  /** Copy a notification's link; resolves to whether it was copied. */
  copyLink: (notification: UnifiedNotification) => Promise<boolean>;
  /** Mark an email thread read, as Mail's Mark Read does. */
  markEmailRead: (threadId: string) => Promise<void>;
  /**
   * The item's Mute and Notification settings, as its other menus offer
   * them. A dialog one of them opens hands the keyboard to `restoreFocus`
   * once it is dismissed.
   */
  notificationItems: (restoreFocus: () => void) => SoupEntityActionItem[];
};

export type NotificationsInboxContext = {
  /** Answer what a row asks for: approve access, answer a join request. */
  requests: InboxRequests;
  /**
   * Create what a row's open menu needs from the app, under that menu's
   * owner, for `entity`, the item the row is filed under.
   */
  createRowMenu: (entity: Accessor<EntityData>) => InboxRowMenu;
  /** Create a feed for `scope` under the caller's owner. */
  createFeed: (scope: Accessor<InboxScope>) => InboxFeedSource;
  /**
   * A Macro user's short name: their first name. Read reactively; it
   * resolves after it loads.
   */
  userName: (userId: string) => string | undefined;
  /** Resolve a team join sender's displayable mailbox when the notice has no name. */
  memberEmail?: (userId: string) => string | undefined;
  /**
   * The sender a notification names itself, which outranks a Macro user's
   * name: a GitHub login, or a discussion's sender display name.
   */
  senderName: (notification: UnifiedNotification) => string | undefined;
  /** Open a page outside Macro, such as a pull request. */
  openUrl: (url: string) => void;
  /** Where the reader's filters are kept between visits. */
  filterStorage: {
    read: () => string | null;
    write: (value: string) => void;
  };
  /** Where the reader's display options (Condensed) are kept between visits. */
  displayStorage: {
    read: () => string | null;
    write: (value: string) => void;
  };
};

const Context = createContext<NotificationsInboxContext>();

export const NotificationsInboxProvider = Context.Provider;

export function useNotificationsInboxContext(): NotificationsInboxContext {
  const context = useContext(Context);
  if (!context) throw new Error('NotificationsInboxProvider is required');
  return context;
}
