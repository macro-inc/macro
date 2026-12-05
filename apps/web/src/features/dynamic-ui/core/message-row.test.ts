import type { PreviewItem } from '@queries/preview';
import type { MessageContext } from '@queries/preview/types';
import { describe, expect, it } from 'vitest';
import { messageRow } from './message-row';

const userName = (senderId: string) =>
  senderId === 'macro|ada@example.com' ? 'Ada' : senderId;

function message(overrides: Partial<MessageContext> = {}): MessageContext {
  return {
    id: 'message-1',
    attachments: [],
    content: 'The fix ships today.',
    created_at: '2026-12-03T15:00:00Z',
    mentions: [],
    parent: { type: 'channel', id: 'channel-1' },
    reactions: [],
    sender_id: 'macro|ada@example.com',
    updated_at: '2026-12-03T15:00:00Z',
    ...overrides,
  };
}

function channel(messageContext?: MessageContext): PreviewItem {
  return {
    id: 'channel-1',
    type: 'channel',
    access: 'access',
    loading: false,
    rawName: 'Support',
    name: 'Support',
    messageContext,
  };
}

describe('messageRow', () => {
  it('shows who wrote a message, its words and its channel', () => {
    expect(messageRow(channel(message()), 'message-1', userName)).toEqual({
      state: 'ready',
      channelName: 'Support',
      message: {
        author: 'Ada',
        createdAt: '2026-12-03T15:00:00Z',
        snippet: 'The fix ships today.',
        threadId: undefined,
      },
    });
  });

  it('opens a reply inside its thread', () => {
    const row = messageRow(
      channel(message({ thread_id: 'root-1' })),
      'message-1',
      userName
    );
    expect(row.state === 'ready' && row.message?.threadId).toBe('root-1');
  });

  it('says what a message with no words sent', () => {
    const snippetOf = (...entityTypes: string[]) => {
      const row = messageRow(
        channel(
          message({
            content: '',
            attachments: entityTypes.map((entity_type, index) => ({
              id: `attachment-${index}`,
              created_at: '2026-12-03T15:00:00Z',
              entity_id: `entity-${index}`,
              entity_type,
            })),
          })
        ),
        'message-1',
        userName
      );
      return row.state === 'ready' ? row.message?.snippet : undefined;
    };
    expect(snippetOf('static/image')).toBe('Sent an image');
    expect(snippetOf('static/image', 'static/image')).toBe('Sent 2 images');
    expect(snippetOf('static/video')).toBe('Sent a video');
    expect(snippetOf('static/audio')).toBe('Sent a voice memo');
    expect(snippetOf('document')).toBe('Sent a file');
    expect(snippetOf('static/image', 'document')).toBe('Sent 2 attachments');
    // A shared channel or company isn't a file: it is only an attachment.
    expect(snippetOf('crm_company')).toBe('Sent an attachment');
    expect(snippetOf('static/image', 'channel')).toBe('Sent an attachment');
  });

  it('names the channel before the message itself loads', () => {
    expect(messageRow(channel(), 'message-1', userName)).toEqual({
      state: 'ready',
      channelName: 'Support',
      message: undefined,
    });
  });

  it('shows nothing of a message the viewer cannot read, or one that is gone', () => {
    expect(
      messageRow(
        {
          id: 'channel-1',
          type: 'channel',
          loading: false,
          access: 'no_access',
        },
        'message-1',
        userName
      )
    ).toEqual({ state: 'no_access' });
    expect(
      messageRow(
        {
          id: 'channel-1',
          type: 'channel',
          loading: false,
          access: 'does_not_exist',
        },
        'message-1',
        userName
      )
    ).toEqual({ state: 'deleted' });
    expect(
      messageRow(
        channel(message({ deleted_at: '2026-12-03T16:00:00Z' })),
        'message-1',
        userName
      )
    ).toEqual({ state: 'deleted' });
  });
});
