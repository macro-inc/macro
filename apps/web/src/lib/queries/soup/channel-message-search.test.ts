import { UNKNOWN_CHANNEL_NAME } from '@channel/group-chat-name';
import { DefaultFilename } from '@core/constant/filename';
import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import { describe, expect, it, vi } from 'vitest';
import { createSearchResponseItemMapper } from './transform-utils';

// The block registry loads UI modules the test environment can't; like the
// real one, this names any block without a default name "Unknown Filename".
vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: () => 'Unknown Filename',
  itemToSafeName: vi.fn(),
}));
vi.mock('@core/context/channels', () => ({ useChannelDirectory: vi.fn() }));
vi.mock('@core/user', () => ({ emailToId: vi.fn() }));

const message = {
  type: 'channelMessage',
  id: 'channel',
  channel_id: 'channel',
  channel_type: 'private',
  message_id: 'message',
  sender_id: 'macro|sender@example.com',
  highlight: { content: ['the <macro_em>launch</macro_em> plan'] },
  created_at: '2026-11-30T18:00:00Z',
  updated_at: '2026-11-30T18:00:00Z',
} satisfies UnifiedSearchResponseItem;

describe('channel message search results', () => {
  it('names a message by the channel name the server sent when the directory has not loaded the channel', () => {
    const [entity] = createSearchResponseItemMapper([])(
      { ...message, channel_name: 'Ana Lopez, Sam Lee, Kai Chen, Noor Ali' },
      'launch'
    );

    expect(entity).toMatchObject({
      type: 'channel_message',
      channelName: 'Ana Lopez, Sam Lee, Kai Chen, Noor Ali',
      name: 'Ana Lopez, Sam Lee, Kai Chen, Noor Ali',
    });
  });

  it("prefers the directory's name, as the channel's own row does", () => {
    const [entity] = createSearchResponseItemMapper([
      { id: 'channel', name: 'launch team' },
    ])({ ...message, channel_name: 'launch' }, 'launch');

    expect(entity).toMatchObject({ channelName: 'launch team' });
  });

  it('never names a message whose channel name is unknown like a document', () => {
    const [entity] = createSearchResponseItemMapper([])(message, 'launch');

    expect(entity).toMatchObject({ channelName: UNKNOWN_CHANNEL_NAME });
    expect(entity).not.toMatchObject({ channelName: DefaultFilename });
  });
});
