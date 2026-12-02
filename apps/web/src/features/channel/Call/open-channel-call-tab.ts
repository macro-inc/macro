import { globalSplitManager } from '@app/signal/splitLayout';
import { URL_PARAMS } from '@channel/Channel/link';
import {
  isNativeCallEnabled,
  setNativeCallKitVideoOverlayMode,
} from './use-callkit';

/**
 * Focuses the channel split (opens if needed) and switches to the Call tab
 * without triggering join-call flows.
 */
export async function openChannelCallTab(
  channelId: string,
  options?: { callId: string }
): Promise<void> {
  const manager = globalSplitManager();
  if (!manager || !channelId) return;

  const existing = manager.getSplitByContent('channel', channelId);
  if (existing) {
    existing.activate();
  } else {
    manager.openWithSplit(
      { type: 'channel', id: channelId },
      { activate: true, referredFrom: 'sidebar' }
    );
  }

  // Native calls own their call surface. Activating the same channel alone
  // cannot reopen a minimized native overlay.
  if (isNativeCallEnabled() && !options?.callId) {
    await setNativeCallKitVideoOverlayMode('expanded');
    return;
  }

  const orchestrator = manager.getOrchestrator();
  const handle = await orchestrator.getBlockHandle(channelId, 'channel');
  await handle?.goToLocationFromParams({
    [URL_PARAMS.openCallTab]: options?.callId ?? 'true',
  });
}
