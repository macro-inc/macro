import { URL_PARAMS } from '@channel/Channel/link';
import { focusChannelSplit } from './focus-channel-split';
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
  const manager = focusChannelSplit(channelId, 'sidebar');
  if (!manager) return;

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
