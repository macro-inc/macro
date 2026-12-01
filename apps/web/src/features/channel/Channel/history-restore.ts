import type { NavigationCause } from '@components/app/split-layout/layoutManager';
import type { MessageTimelineStateSnapshot } from './Channel';

/** Whether the pane arrived by Back or Forward. */
export function isHistoryNavigation(cause: NavigationCause): boolean {
  return cause === 'history-back' || cause === 'history-forward';
}

/**
 * The messages state to return to when Back or Forward lands on a channel:
 * the snapshot captured when the reader left that entry, when it holds a
 * scroll position. A history entry keeps the target it was first opened at,
 * so a host that gets one here opens on it instead of on that target.
 */
export function historyRestoreSnapshot(
  cause: NavigationCause,
  captured: MessageTimelineStateSnapshot | undefined
): MessageTimelineStateSnapshot | undefined {
  if (!isHistoryNavigation(cause) || captured?.scroll === undefined) return;
  return captured;
}
