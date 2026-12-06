import { useMaybePreviewPanel } from '@components/app/PreviewPanel';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { useChannelName } from '@core/context/channels';
import { untrack } from 'solid-js';
import { channelFallbackNameFromState } from '../utils/link';

/**
 * The channel block's name for its channel: the directory's, or until the
 * directory names it, the name whatever opened the block knew it by (a
 * notification, say). An inline preview carries that name on its target; a
 * split, in its entry's state.
 */
export function useChannelBlockName(channelId: string) {
  const preview = useMaybePreviewPanel();
  const panel = useSplitPanelOrThrow();
  const openedName = untrack(() =>
    preview
      ? preview.previewTarget().fallbackName
      : channelFallbackNameFromState(panel.handle.currentEntryState())
  );
  return useChannelName(channelId, openedName);
}
