import type { UnifiedNotification } from '@notifications/types';
import { describe, expect, it } from 'vitest';
import type { NotificationInboxRow } from '../context/notifications-inbox-context';
import type { InboxRowType } from '../core/inbox-row';
import {
  feedCardLines,
  feedEarlierCount,
  feedReplyName,
  feedReplyTarget,
} from './feed-card';

const message = (id: string, sender: string, text: string) =>
  ({
    id,
    entity_type: 'channel',
    entity_id: 'channel-a',
    sender_id: `macro|${sender}@example.com`,
    created_at: '2026-01-01T10:00:00Z',
    notification_metadata: {
      tag: 'channel_message_send',
      content: {
        messageId: id,
        channelType: 'public',
        channelName: 'general',
        messageContent: text,
      },
    },
  }) as unknown as UnifiedNotification;

const mention = (messageId: string, threadId: string | null) =>
  ({
    id: `mention-${messageId}`,
    entity_type: 'channel',
    entity_id: 'channel-a',
    sender_id: 'macro|ana@example.com',
    created_at: '2026-01-01T10:00:00Z',
    notification_metadata: {
      tag: 'channel_mention',
      content: {
        messageId,
        threadId,
        channelType: 'public',
        channelName: 'general',
        messageContent: 'ping',
      },
    },
  }) as unknown as UnifiedNotification;

const row = (
  type: InboxRowType,
  notifications: UnifiedNotification[],
  overrides: Partial<NotificationInboxRow> = {}
): NotificationInboxRow => ({
  id: 'row',
  type,
  alsoListedAs: [],
  revision: 'rev',
  latestAt: 1,
  actions: [],
  unseen: true,
  count: notifications.length,
  content: {
    entity: { type: 'channel', id: 'channel-a', name: 'general' } as never,
    notifications,
  },
  ...overrides,
});

const names = {
  userName: (id: string) => (id === 'macro|ana@example.com' ? 'Ana' : 'Bo'),
  senderName: () => undefined,
};

describe('feedReplyTarget', () => {
  it('answers a channel’s messages in the channel', () => {
    expect(
      feedReplyTarget(row('channel_messages', [message('m-1', 'ana', 'Hi')]))
    ).toEqual({ channelId: 'channel-a' });
  });

  it('answers a thread row in its thread', () => {
    expect(
      feedReplyTarget(
        row('channel_thread', [message('m-2', 'ana', 'Hi')], {
          threadId: 'root-1',
        })
      )
    ).toEqual({ channelId: 'channel-a', threadId: 'root-1' });
  });

  it('answers a mention inside a thread in that thread', () => {
    expect(
      feedReplyTarget(row('channel_mention', [mention('m-3', 'root-2')]))
    ).toEqual({ channelId: 'channel-a', threadId: 'root-2' });
  });

  it('answers a mention in a top-level message in the channel', () => {
    expect(
      feedReplyTarget(row('channel_mention', [mention('m-4', null)]))
    ).toEqual({ channelId: 'channel-a', threadId: undefined });
    // A top-level message can name itself as its thread.
    expect(
      feedReplyTarget(row('channel_mention', [mention('m-5', 'm-5')]))
    ).toEqual({ channelId: 'channel-a', threadId: undefined });
  });

  it('gives no reply box to a row that is not channel messages', () => {
    const task = row('task', [message('m-6', 'ana', 'Hi')], {
      content: {
        entity: { type: 'task', id: 'task-a', name: 'Task' } as never,
        notifications: [],
      },
    });
    expect(feedReplyTarget(task)).toBeUndefined();
    // A document's comments are filed under the document, not a channel.
    expect(
      feedReplyTarget(row('discussion_messages', [message('m-7', 'ana', 'Hi')]))
    ).toBeUndefined();
  });
});

describe('feedReplyName', () => {
  it('names a channel as its row does, and a direct message by its person', () => {
    expect(
      feedReplyName(row('channel_messages', [message('m-1', 'ana', 'Hi')]))
    ).toBe('#general');

    const direct = {
      id: 'dm-1',
      entity_type: 'channel',
      entity_id: 'channel-a',
      sender_id: 'macro|ana@example.com',
      created_at: '2026-01-01T10:00:00Z',
      notification_metadata: {
        tag: 'channel_message_send',
        content: {
          messageId: 'dm-1',
          channelType: 'directMessage',
          channelName: 'Ana Lee',
          messageContent: 'Hi',
        },
      },
    } as unknown as UnifiedNotification;
    expect(
      feedReplyName(
        row('channel_messages', [direct], {
          content: {
            entity: { type: 'channel', id: 'channel-a', name: 'Ana' } as never,
            notifications: [direct],
          },
        })
      )
    ).toBe('Ana');
  });
});

describe('feedCardLines', () => {
  it('lists a row’s notifications oldest first, each with its sender', () => {
    const newest = message('m-2', 'bo', 'Second');
    const oldest = message('m-1', 'ana', 'First');
    const lines = feedCardLines(
      row('channel_messages', [newest, oldest], {
        actor: { kind: 'user', id: 'macro|bo@example.com' },
      }),
      names
    );

    expect(lines.map((line) => [line.by, line.text])).toEqual([
      ['Ana', 'First'],
      ['Bo', 'Second'],
    ]);
    expect(lines.map((line) => line.notification)).toEqual([oldest, newest]);
  });
});

describe('feedEarlierCount', () => {
  it('counts the notifications a row stands for beyond the loaded ones', () => {
    const loaded = [message('m-1', 'ana', 'First')];
    expect(
      feedEarlierCount(row('channel_messages', loaded, { count: 14 }))
    ).toBe(13);
    expect(feedEarlierCount(row('channel_messages', loaded))).toBe(0);
  });
});
