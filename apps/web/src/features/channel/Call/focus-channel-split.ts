import { globalSplitManager } from '@app/signal/splitLayout';
import type { ReferredFrom } from '@components/app/split-layout/layoutManager';

/**
 * Focus the channel's split, opening one when it isn't open, and return the
 * split manager; undefined when this page has no split layout.
 */
export function focusChannelSplit(
  channelId: string,
  referredFrom: ReferredFrom
) {
  const manager = globalSplitManager();
  if (!manager || !channelId) return undefined;

  const existing = manager.getSplitByContent('channel', channelId);
  if (existing) {
    existing.activate();
  } else {
    manager.openWithSplit(
      { type: 'channel', id: channelId },
      { activate: true, referredFrom }
    );
  }
  return manager;
}
