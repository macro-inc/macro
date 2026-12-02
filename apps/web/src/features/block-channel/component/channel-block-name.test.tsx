/**
 * @vitest-environment jsdom
 */

import { PreviewPanelContext } from '@components/app/PreviewPanel';
import type { EntryState } from '@components/app/split-layout/layoutManager';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { channelUuid } from '@queries/channel/tests/channel-uuid';
import { directoryChannel } from '@queries/channel/tests/directory-channel';
import { fillingDirectory } from '@queries/channel/tests/filling-directory';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';
import { channelFallbackNameState } from '../utils/link';
import { useChannelBlockName } from './channel-block-name';

const split = vi.hoisted(() => ({
  entryState: undefined as EntryState | undefined,
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({
    handle: { currentEntryState: () => split.entryState },
  }),
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|viewer@example.com',
  useIsAuthenticated: () => () => true,
}));

afterEach(() => {
  cleanup();
  split.entryState = undefined;
});

const CHANNEL_ID = channelUuid('feedback');

function Title() {
  const name = useChannelBlockName(CHANNEL_ID);
  return <h1>{name() ?? 'New Channel'}</h1>;
}

it('names a split channel as its opener did until the directory names it', () => {
  split.entryState = channelFallbackNameState('customer-feedback');
  const { directory, fill } = fillingDirectory();
  render(() => (
    <ChannelDirectoryProvider directory={directory}>
      <Title />
    </ChannelDirectoryProvider>
  ));
  expect(screen.getByRole('heading').textContent).toBe('customer-feedback');

  fill([directoryChannel(CHANNEL_ID, { name: 'customer-voice' })]);
  expect(screen.getByRole('heading').textContent).toBe('customer-voice');
});

it('names a previewed channel from the preview target, not the host split', () => {
  split.entryState = channelFallbackNameState('host split');
  const { directory } = fillingDirectory();
  render(() => (
    <ChannelDirectoryProvider directory={directory}>
      <PreviewPanelContext
        previewTarget={{
          blockType: 'channel',
          blockId: CHANNEL_ID,
          aliasContext: undefined,
          fallbackName: 'customer-feedback',
        }}
      >
        <Title />
      </PreviewPanelContext>
    </ChannelDirectoryProvider>
  ));
  expect(screen.getByRole('heading').textContent).toBe('customer-feedback');
});
