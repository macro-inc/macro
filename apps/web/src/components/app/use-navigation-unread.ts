import {
  MAIL_ROW_TYPES,
  unreadChatRows,
  unreadRows,
} from '@app/features/notifications-inbox/core/inbox-unread';
import {
  createNavigationUnread,
  type NavigationUnreadCounts,
} from '@app/features/notifications-inbox/queries/inbox-unread';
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

type CountSection = (
  unread: NavigationUnreadCounts,
  options: { passwords: boolean }
) => number | undefined;

/**
 * What each section counts: the row count of the unread list its view
 * shows. Notifications lists inbox rows. Channels lists conversations and
 * Mail lists threads, which the server counts from those lists' own
 * filters; from a server that sends only inbox rows they fall back to the
 * rows of their kind. While the server cannot count Mail it has no count:
 * the inbox's mail rows are a different number, and showing them would make
 * the badge jump when the count returns.
 */
const COUNTED_SECTIONS: Record<string, CountSection> = {
  home: (unread, options) => unreadRows(unread.inbox, options),
  notifications: (unread, options) => unreadRows(unread.inbox, options),
  channels: (unread) => unread.channels ?? unreadChatRows(unread.inbox),
  mail: (unread, options) => {
    if (unread.mail === null) return undefined;
    return (
      unread.mail ??
      unreadRows(unread.inbox, { ...options, rowTypes: MAIL_ROW_TYPES })
    );
  },
};

const NOTHING_UNREAD: NavigationUnreadCounts = { inbox: [] };

/**
 * What each section holds unread, pushed by the server on one stream. A dot
 * and its number always agree, and the number is the row count of the
 * unread list the section's view shows: inbox rows for Notifications,
 * conversations for Channels, Important threads for Mail. Numbers show only
 * while
 * `enableNavigationUnreadCounts` is on, or when `alwaysCount` asks for them.
 */
export function useNavigationUnread(
  options: NavigationUnreadOptions = {}
): NavigationUnread {
  const userId = useUserId();
  const passwordsFlag = useFeatureFlag(enablePasswords);
  const counts = createNavigationUnread({
    client: getGraphqlSoupClient,
    enabled: () => Boolean(userId()),
    onReconnected: subscribeGraphqlSoupReconnected,
  });

  const rows = (id: string): number | undefined => {
    const countRows = COUNTED_SECTIONS[id];
    if (!countRows) return undefined;
    return countRows(counts() ?? NOTHING_UNREAD, {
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
