import { useNavigationUnread } from '@components/app/use-navigation-unread';
import { fireAndForget } from '@core/util/fireAndForget';
import { isMacDesktopPlatform } from '@core/util/platform';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { createEffect, onCleanup } from 'solid-js';

/** The badge when the unread state is known but its number is not. */
const UNREAD_DOT = '•';

/**
 * Set once a native build refuses the badge command: desktop builds made
 * before the window capability allowed it reject every call, so the remotely
 * loaded web bundle stops asking for the rest of the session.
 */
let badgeUnsupported = false;

function isBadgeAclRefusal(error: unknown): boolean {
  const message = error instanceof Error ? error.message : String(error);
  return (
    message.includes('set_badge_label') &&
    message.includes('not allowed by ACL')
  );
}

function setDockBadge(label: string | undefined): void {
  if (badgeUnsupported) return;
  const work = getCurrentWindow()
    .setBadgeLabel(label)
    .catch((error: unknown) => {
      if (!isBadgeAclRefusal(error)) throw error;
      badgeUnsupported = true;
    });
  fireAndForget(work, 'dock-badge');
}

/**
 * Badges the macOS Dock icon with the unread notification count, the number
 * the mobile dock's bell shows. Reading or finishing the notifications lowers
 * it, and it clears at zero and when the app signs out. Native builds that
 * lack the badge capability get no badge and report nothing.
 */
export function useDockBadge(): void {
  if (!isMacDesktopPlatform()) return;

  const unread = useNavigationUnread({
    homeIsNotifications: true,
    alwaysCount: true,
  });

  const label = (): string | undefined => {
    const count = unread.count('home');
    if (count !== undefined) return count > 0 ? String(count) : undefined;
    return unread.has('home') ? UNREAD_DOT : undefined;
  };

  createEffect(() => {
    setDockBadge(label());
  });

  onCleanup(() => {
    setDockBadge(undefined);
  });
}
