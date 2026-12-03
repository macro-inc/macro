import type { UnifiedNotification } from '@notifications/types';
import { describe, expect, it } from 'vitest';
import type { NotificationInboxRow } from '../context/notifications-inbox-context';
import type { InboxRowType } from '../core/inbox-row';
import {
  feedCardBody,
  feedCardLines,
  feedCommentThreads,
  feedConversation,
  feedEarlierCount,
  feedReplyName,
  feedShownByCard,
  feedThreadRoot,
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
  }) as UnifiedNotification;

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
  }) as UnifiedNotification;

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

const reply = (messageId: string, threadId: string) =>
  ({
    id: `reply-${messageId}`,
    entity_type: 'channel',
    entity_id: 'channel-a',
    sender_id: 'macro|ana@example.com',
    created_at: '2026-01-01T10:00:00Z',
    notification_metadata: {
      tag: 'channel_message_reply',
      content: {
        messageId,
        threadId,
        channelType: 'public',
        channelName: 'general',
        messageContent: 'reply',
      },
    },
  }) as UnifiedNotification;

const comment = (
  tag:
    | 'commented_on_document'
    | 'replied_to_document_comment_thread'
    | 'mentioned_in_document_comment',
  commentId: string,
  threadId: string | number
) =>
  ({
    id: `comment-${commentId}`,
    entity_type: 'document',
    entity_id: 'doc-a',
    sender_id: 'macro|ana@example.com',
    created_at: '2026-01-01T10:00:00Z',
    notification_metadata: {
      tag,
      content: { commentId, threadId, documentName: 'Plan', text: 'Hm' },
    },
  }) as UnifiedNotification;

const documentRow = (
  notifications: UnifiedNotification[],
  entity: object = {
    type: 'document',
    id: 'doc-a',
    name: 'Plan',
    fileType: 'md',
  }
) =>
  row('discussion_messages', notifications, {
    content: { entity: entity as never, notifications },
  });

describe('feedConversation', () => {
  it('names each top-level message a channel’s row is about, oldest first', () => {
    // A row lists its notifications newest first.
    expect(
      feedConversation(
        row('channel_messages', [
          message('m-2', 'bo', 'Second'),
          message('m-1', 'ana', 'First'),
        ])
      )
    ).toEqual({
      channelId: 'channel-a',
      rootIds: ['m-1', 'm-2'],
      repliedRootIds: [],
    });
  });

  it('stands a thread row for its thread’s first message alone', () => {
    expect(
      feedConversation(
        row(
          'channel_thread',
          [reply('r-2', 'root-1'), reply('r-1', 'root-1')],
          {
            threadId: 'root-1',
          }
        )
      )
    ).toEqual({
      channelId: 'channel-a',
      rootIds: ['root-1'],
      // Its replies show: the row is about them.
      repliedRootIds: ['root-1'],
    });
  });

  it('maps a notification inside a thread to its thread, once', () => {
    expect(
      feedConversation(
        row('channel_mention', [
          mention('m-5', 'root-2'),
          mention('m-4', null),
          mention('m-3', 'root-2'),
          // A top-level message can name itself as its thread.
          mention('m-2', 'm-2'),
        ])
      )
    ).toEqual({
      channelId: 'channel-a',
      rootIds: ['m-2', 'root-2', 'm-4'],
      // Only the thread a mention is inside shows its replies.
      repliedRootIds: ['root-2'],
    });
  });

  it('is none for a row that is not channel messages', () => {
    const task = row('task', [message('m-6', 'ana', 'Hi')], {
      content: {
        entity: { type: 'task', id: 'task-a', name: 'Task' } as never,
        notifications: [],
      },
    });
    expect(feedConversation(task)).toBeUndefined();
    // A document's comments are filed under the document, not a channel.
    expect(
      feedConversation(
        row('discussion_messages', [message('m-7', 'ana', 'Hi')])
      )
    ).toBeUndefined();
  });
});

describe('feedThreadRoot', () => {
  it('names the top-level message each notification stands for', () => {
    const mentions = row('channel_mention', [mention('m-3', 'root-2')]);
    expect(feedThreadRoot(mentions, mention('m-3', 'root-2'))).toBe('root-2');
    expect(feedThreadRoot(mentions, mention('m-4', null))).toBe('m-4');
    // Every notification of a thread row stands for the thread.
    const thread = row('channel_thread', [reply('r-1', 'other')], {
      threadId: 'root-1',
    });
    expect(feedThreadRoot(thread, reply('r-1', 'other'))).toBe('root-1');
  });
});

describe('feedCommentThreads', () => {
  it('names each comment thread a Markdown document’s row is about, oldest first, once', () => {
    expect(
      feedCommentThreads(
        documentRow([
          comment('replied_to_document_comment_thread', 'c-4', 'c-1'),
          comment('mentioned_in_document_comment', 'c-3', 'c-3'),
          comment('commented_on_document', 'c-1', 'c-1'),
        ])
      )
    ).toEqual({
      document: { id: 'doc-a', fileType: 'md', subType: undefined },
      threadIds: ['c-1', 'c-3'],
    });
  });

  it('is none for a row with a comment numbered before comments were messages', () => {
    // No message thread can be read by a number: the card keeps the text of
    // every comment on the row, the readable ones too.
    for (const legacy of [7, '7']) {
      const row = documentRow([
        comment('commented_on_document', 'c-2', legacy),
        comment('commented_on_document', 'c-1', 'c-1'),
      ]);
      expect(feedCommentThreads(row)).toBeUndefined();
      expect(feedCardBody(row)).toEqual({ kind: 'notifications' });
    }
  });

  it('is none for another kind of file, and for a document row with no comment', () => {
    expect(
      feedCommentThreads(
        documentRow([comment('commented_on_document', 'c-1', 'c-1')], {
          type: 'document',
          id: 'doc-a',
          name: 'Deck',
          fileType: 'pdf',
        })
      )
    ).toBeUndefined();
    expect(
      feedCommentThreads(documentRow([message('m-1', 'ana', 'Shared')]))
    ).toBeUndefined();
  });
});

describe('feedCardBody', () => {
  const emailRow = row('email', [], {
    content: {
      entity: { type: 'email', id: 'thread-a', name: 'Visit' } as never,
      notifications: [],
    },
  });

  it('picks what a card is made of from the kind of row', () => {
    expect(
      feedCardBody(row('channel_messages', [message('m-1', 'ana', 'Hi')]))
    ).toEqual({
      kind: 'conversation',
      channelId: 'channel-a',
      rootIds: ['m-1'],
      repliedRootIds: [],
    });
    expect(feedCardBody(emailRow)).toEqual({
      kind: 'email',
      threadId: 'thread-a',
    });
    expect(
      feedCardBody(
        documentRow([comment('commented_on_document', 'c-1', 'c-1')])
      ).kind
    ).toBe('comments');
    const taskRow = row('task', [], {
      content: {
        entity: {
          type: 'document',
          id: 'task-a',
          name: 'Task',
          fileType: 'md',
          subType: { type: 'task' },
        } as never,
        notifications: [],
      },
    });
    expect(feedCardBody(taskRow)).toEqual({
      kind: 'document',
      document: {
        id: 'task-a',
        fileType: 'md',
        subType: { type: 'task' },
      },
    });
    expect(
      feedCardBody(
        row('pull_request', [], {
          content: {
            entity: {
              type: 'foreign',
              foreignSource: 'github_pull_request',
              id: 'pr-a',
              name: 'PR',
            } as never,
            notifications: [],
          },
        })
      )
    ).toEqual({ kind: 'pull_request', foreignEntityId: 'pr-a' });
    expect(
      feedCardBody(
        row('agent', [], {
          content: {
            entity: {
              type: 'agent_session',
              id: 'session-a',
              name: 'Session',
            } as never,
            notifications: [],
          },
        })
      )
    ).toEqual({ kind: 'agent_session', sessionId: 'session-a' });
    expect(
      feedCardBody(
        row('discussion_messages', [], {
          content: {
            entity: { type: 'initiative', id: 'p-a', name: 'Roadmap' } as never,
            notifications: [],
          },
        })
      )
    ).toEqual({ kind: 'notifications' });
  });

  it('shows every row by its card alone but a Markdown document’s, whose editor is claimed', () => {
    expect(
      feedShownByCard(row('channel_messages', [message('m-1', 'ana', 'Hi')]))
    ).toBe(true);
    expect(feedShownByCard(emailRow)).toBe(true);
    expect(
      feedShownByCard(
        documentRow([comment('commented_on_document', 'c-1', 'c-1')])
      )
    ).toBe(true);
    expect(
      feedShownByCard(
        row('task', [], {
          content: {
            entity: {
              type: 'document',
              id: 'doc-a',
              name: 'Plan',
              fileType: 'md',
            } as never,
            notifications: [],
          },
        })
      )
    ).toBe(false);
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
    } as UnifiedNotification;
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
