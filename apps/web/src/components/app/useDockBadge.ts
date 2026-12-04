import { useNavigationUnread } from '@components/app/use-navigation-unread';
import { fireAndForget } from '@core/util/fireAndForget';
import { isMacDesktopPlatform } from '@core/util/platform';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { createEffect, onCleanup } from 'solid-js';

/** The badge when the unread state is known but its number is not. */
const UNREAD_DOT = '•';

/**
 * Badges the macOS Dock icon with the unread notification count, the number
 * the mobile dock's bell shows. Reading or finishing the notifications lowers
 * it, and it clears at zero and when the app signs out.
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
    fireAndForget(getCurrentWindow().setBadgeLabel(label()), 'dock-badge');
  });

  onCleanup(() => {
    fireAndForget(getCurrentWindow().setBadgeLabel(undefined), 'dock-badge');
  });
}
