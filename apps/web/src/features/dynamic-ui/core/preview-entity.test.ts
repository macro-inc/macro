import { describe, expect, it } from 'vitest';
import { previewEntity } from './preview-entity';

describe('previewEntity', () => {
  it('loads a channel message through its channel, at the message', () => {
    expect(
      previewEntity({
        id: 'message-id',
        type: 'channel_message',
        channelId: 'channel-id',
      })
    ).toEqual({ type: 'channel', id: 'channel-id', messageId: 'message-id' });
  });

  it('loads nothing for a message without its channel or a kind with no preview', () => {
    expect(
      previewEntity({ id: 'message-id', type: 'channel_message' })
    ).toBeUndefined();
    expect(
      previewEntity({ id: 'thread-id', type: 'channel_thread', channelId: '' })
    ).toBeUndefined();
    expect(previewEntity({ id: 'user-id', type: 'user' })).toBeUndefined();
    expect(previewEntity({ id: 'db-id', type: 'database' })).toBeUndefined();
  });

  it('keeps documents and email threads loadable', () => {
    expect(previewEntity({ id: 'doc-id', type: 'document' })).toEqual({
      type: 'document',
      id: 'doc-id',
    });
    expect(previewEntity({ id: 'thread-id', type: 'email_thread' })).toEqual({
      type: 'email',
      id: 'thread-id',
    });
  });
});
