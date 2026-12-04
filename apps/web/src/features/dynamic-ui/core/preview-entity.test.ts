import { describe, expect, it } from 'vitest';
import { messageTarget, previewEntity } from './preview-entity';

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

describe('messageTarget', () => {
  it('names a message or a thread with its channel', () => {
    expect(
      messageTarget({
        id: 'message-1',
        type: 'channel_message',
        channelId: 'channel-1',
      })
    ).toEqual({ channelId: 'channel-1', messageId: 'message-1' });
    expect(
      messageTarget({
        id: 'root-1',
        type: 'channel_thread',
        channelId: 'channel-1',
      })
    ).toEqual({ channelId: 'channel-1', messageId: 'root-1' });
  });

  it('names nothing for a message without its channel, or a ref that is no message', () => {
    expect(
      messageTarget({ id: 'message-1', type: 'channel_message' })
    ).toBeUndefined();
    expect(messageTarget({ id: 'channel-1', type: 'channel' })).toBeUndefined();
    expect(messageTarget({ id: 'doc-1', type: 'document' })).toBeUndefined();
  });
});
