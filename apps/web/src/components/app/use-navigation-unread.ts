import {
  type InboxUnreadCount,
  MAIL_ROW_TYPES,
  unreadChatRows,
  unreadRows,
} from '@app/features/notifications-inbox/core/inbox-unread';
import { createInboxUnread } from '@app/features/notifications-inbox/queries/inbox-unread';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import {
  enableNavigationUnreadCounts,
  enablePasswords,
  isFeatureEnabled,
} from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import {
  getGraphqlSoupClient,
  subscribeGraphqlSoupReconnected,
} from '@service-storage/graphql-soup';

/** What a navigation section shows about unread notifications. */
export type NavigationUnread = {
  /** Whether the section holds anything unread: its dot. */
  has: (id: string) => boolean;
  /**
   * How many unread notifications the section holds: the number beside its
   * dot. Undefined for a section that shows no number.
   */
  count: (id: string) => number | undefined;
};

/** Where the navigation shows unread state. */
export type NavigationUnreadOptions = {
  /**
   * Home stands in for Notifications, as the mobile dock's bell does, so it
   * carries the number. Beside a Notifications section it keeps a dot: the
   * number would repeat the one next to it.
   */
  homeIsNotifications?: boolean;
  /**
   * Report numbers whatever the navigation-numbers flag says. For a surface
   * that is only a number, such as the macOS Dock badge, where the flag's
   * sidebar and mobile-dock rollout does not apply.
   */
  alwaysCount?: boolean;
};

type CountRows = (
  counts: readonly InboxUnreadCount[],
  options: { passwords: boolean }
) => number;

/** The unread notifications inbox rows each section counts. */
const COUNTED_SECTIONS: Record<string, CountRows> = {
  home: unreadRows,
  notifications: unreadRows,
  channels: unreadChatRows,
  mail: (counts, options) =>
    unreadRows(counts, { ...options, rowTypes: MAIL_ROW_TYPES }),
};

/**
 * Unread rows of the notifications inbox by section, pushed by the server.
 * A dot and its number always agree. They match what the Notifications view
 * lists as unread, except Chat's: those match its own sidebar, which thread
 * replies and reactions leave read. Numbers show only while
 * `enableNavigationUnreadCounts` is on, or when `alwaysCount` asks for them.
 */
export function useNavigationUnread(
  options: NavigationUnreadOptions = {}
): NavigationUnread {
  const userId = useUserId();
  const passwordsFlag = useFeatureFlag(enablePasswords);
  const counts = createInboxUnread({
    client: getGraphqlSoupClient,
    enabled: () => Boolean(userId()),
    onReconnected: subscribeGraphqlSoupReconnected,
  });

  const rows = (id: string): number | undefined => {
    const countRows = COUNTED_SECTIONS[id];
    if (!countRows) return undefined;
    return countRows(counts() ?? [], {
      passwords: !passwordsFlag().loading && passwordsFlag().enabled,
    });
  };

  return {
    has: (id) => (rows(id) ?? 0) > 0,
    count: (id) => {
      if (
        !options.alwaysCount &&
        !isFeatureEnabled(enableNavigationUnreadCounts)
      )
        return undefined;
      if (id === 'home' && !options.homeIsNotifications) return undefined;
      return rows(id);
    },
  };
}
