/**
 * @vitest-environment jsdom
 */

import { ChannelDirectoryProvider } from '@core/context/channels';
import { channelUuid } from '@queries/channel/tests/channel-uuid';
import { directoryChannel } from '@queries/channel/tests/directory-channel';
import { fillingDirectory } from '@queries/channel/tests/filling-directory';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ChannelCreatedIndicator } from '../ChannelCreatedIndicator';

vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|viewer@example.com',
  useIsAuthenticated: () => () => true,
}));

afterEach(cleanup);

const CHANNEL_ID = channelUuid('support');

describe('ChannelCreatedIndicator', () => {
  it('stays on screen while the channel directory starts over, and goes once it says the viewer left', () => {
    const { directory, fill, restart } = fillingDirectory();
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
