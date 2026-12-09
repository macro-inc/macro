import { URL_PARAMS } from '@channel/Channel/link';
import type { CallJoinIntent } from './call-lifecycle';
import { focusChannelSplit } from './focus-channel-split';

/**
 * Focus the channel and carry the selected session through navigation.
 * Only an explicit Start action sends the creation-capable intent.
 */
export async function joinChannelCall(
  channelId: string,
  intent: CallJoinIntent = { kind: 'join' }
): Promise<void> {
  const manager = focusChannelSplit(channelId, 'sidebar');
  if (!manager) return;

  const orchestrator = manager.getOrchestrator();
  const handle = await orchestrator.getBlockHandle(channelId, 'channel');
  await handle?.goToLocationFromParams({
    [URL_PARAMS.joinCall]:
      intent.kind === 'start' ? 'start' : (intent.callId ?? 'true'),
  });
}
