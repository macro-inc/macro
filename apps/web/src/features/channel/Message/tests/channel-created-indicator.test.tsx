/**
 * @vitest-environment jsdom
 */

import { ChannelDirectoryProvider } from '@core/context/channels';
import {
  type ChannelDirectory,
  channelDirectoryState,
  lookupChannel,
} from '@queries/channel/directory';
import type { DirectoryChannel } from '@queries/channel/directory-core';
import { channelUuid } from '@queries/channel/tests/channel-uuid';
import { directoryChannel } from '@queries/channel/tests/directory-channel';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { batch, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ChannelCreatedIndicator } from '../ChannelCreatedIndicator';

vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|viewer@example.com',
}));

afterEach(cleanup);

const CHANNEL_ID = channelUuid('support');

/** A directory the test fills, and starts over empty as the app's does when
 * the cache goes away or comes back. */
function restartingDirectory() {
  const [channels, setChannels] = createSignal<readonly DirectoryChannel[]>([]);
  const [complete, setComplete] = createSignal(false);
  const state = () => channelDirectoryState(channels(), [], complete());
  const directory: ChannelDirectory = {
    channels: () => state().joined,
    complete,
    lookup: (channelId) => lookupChannel(state(), {}, channelId),
    readComplete: async () => state().joined,
    failed: () => false,
    retry: () => {},
    recordView: () => {},
    viewsCurrent: () => true,
    removalsCurrent: () => true,
  };
  return {
    directory,
    fill(next: readonly DirectoryChannel[]) {
      setChannels(next);
      setComplete(true);
    },
    restart() {
      batch(() => {
        setChannels([]);
        setComplete(false);
      });
    },
  };
}

describe('ChannelCreatedIndicator', () => {
  it('stays on screen while the channel directory starts over, and goes once it says the viewer left', () => {
    const { directory, fill, restart } = restartingDirectory();
    render(() => (
      <ChannelDirectoryProvider directory={directory}>
        <ChannelCreatedIndicator channelId={CHANNEL_ID} />
      </ChannelDirectoryProvider>
    ));
    fill([
      directoryChannel(CHANNEL_ID, {
        name: 'Support',
        channelType: 'private',
      }),
    ]);
    const name = screen.getByText('Support');

    restart();
    expect(screen.getByText('Support')).toBe(name);

    fill([
      directoryChannel(CHANNEL_ID, { name: 'Support', isParticipant: false }),
    ]);
    expect(screen.queryByText('Support')).toBeNull();
  });
});
