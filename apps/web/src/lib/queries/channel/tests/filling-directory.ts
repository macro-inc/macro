import { batch, createSignal } from 'solid-js';
import {
  type ChannelDirectory,
  channelDirectoryState,
  lookupChannel,
} from '../directory';
import type { DirectoryChannel } from '../directory-core';

/** A directory that fills when the test says so; its views are current
 * unless `viewsCurrent` is false. */
export function fillingDirectory(viewsCurrent = true) {
  const [channels, setChannels] = createSignal<readonly DirectoryChannel[]>([]);
  const [complete, setComplete] = createSignal(false);
  const [current, setViewsCurrent] = createSignal(viewsCurrent);
  const state = () => channelDirectoryState(channels(), [], complete());
  const directory: ChannelDirectory = {
    channels: () => state().joined,
    complete,
    lookup: (channelId) => lookupChannel(state(), {}, channelId),
    readComplete: async () => state().joined,
    failed: () => false,
    retry: () => {},
    recordView: () => {},
    viewsCurrent: current,
    removalsCurrent: current,
  };
  return {
    directory,
    fill(next: readonly DirectoryChannel[]) {
      setChannels(next);
      setComplete(true);
    },
    /** Starts over empty, as the app's directory does when the cache goes
     * away or comes back; `viewsCurrent` as the new one reports it. */
    restart(viewsCurrentAfter = current()) {
      batch(() => {
        setChannels([]);
        setComplete(false);
        setViewsCurrent(viewsCurrentAfter);
      });
    },
    setChannels,
    setViewsCurrent,
  };
}
