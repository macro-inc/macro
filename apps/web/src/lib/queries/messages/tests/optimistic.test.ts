vi.mock('@queries/messages/subscription', () => ({
  useMessageSubscription: () => {},
}));

/**
 * @vitest-environment jsdom
 */

import type {
  Message as EntityMessage,
  MessageListItem,
  MessageThread,
} from '@service-storage/messages';
import { QueryClient } from '@tanstack/solid-query';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

let testQueryClient: QueryClient;

vi.mock('../../client', () => ({
  get queryClient() {
    return testQueryClient;
  },
}));

vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: vi.fn(), success: vi.fn() },
}));

vi.mock('@service-storage/client', () => ({
  storageServiceClient: {},
}));

import { messageKeys } from '../../messages/keys';
import {
  normalizeChannelMessageSender,
  normalizeThreadReplySender,
} from '../../messages/message-sender';
import {
  optimisticDeleteMessage,
  optimisticInsertMessage,
  optimisticUpdateMessage,
  rollbackDeleteMessage,
  rollbackInsertChannelMessage,
  rollbackUpdateMessage,
} from '../../messages/mutations';
import {
  optimisticAddReaction,
  optimisticRemoveReaction,
  rollbackAddReaction,
  rollbackRemoveReaction,
} from '../../messages/reactions';
import {
  getThreadRepliesQueryKey,
  seedThreadRepliesFromMessageTimeline,
} from '../../messages/thread-replies';
import {
  getMessageTimelineQueryKey,
  type MessageTimelineData,
} from '../../messages/timeline';

function createPaginatedMessage(
  id: string,
  createdAt: string,
  overrides: Partial<MessageListItem> = {}
): MessageListItem {
  return normalizeChannelMessageSender({
    id,
    parent: { type: 'channel', id: 'channel-1' },
    mentions: [],
    state: {
      root_id: id,
      user_id: 'user-1',
      created_at: createdAt,
      updated_at: createdAt,
      resolved: false,
    },
    sender_id: 'user-1',
    content: `Message ${id}`,
    created_at: createdAt,
    updated_at: createdAt,
    deleted_at: undefined,
    edited_at: undefined,
    attachments: [],
    reactions: [],
    thread: {
      preview: [],
      reply_count: 0,
      latest_reply_at: null,
    },
    ...overrides,
  });
}

function createThreadReply(
  id: string,
  createdAt: string,
  overrides: Partial<EntityMessage> = {}
): EntityMessage {
  return normalizeThreadReplySender({
    id,
    parent: { type: 'channel', id: 'channel-1' },
    mentions: [],
    thread_id: 'parent-1',
    sender_id: 'user-1',
    content: `Reply ${id}`,
    created_at: createdAt,
    updated_at: createdAt,
    edited_at: undefined,
    attachments: [],
    reactions: [],
    ...overrides,
  });
}

function createMessageTimelineData(
  pages: Array<Array<MessageListItem>>
): MessageTimelineData {
  return {
    pages: pages.map((items, index) => ({
      entries: items.map((message) => ({ type: 'message' as const, message })),
      next_cursor:
        index === pages.length - 1
          ? null
          : { id: `next-${index}`, created_at: '2024-01-01T00:00:00Z' },
      previous_cursor:
        index === 0
          ? null
          : { id: `prev-${index}`, created_at: '2024-01-01T00:00:00Z' },
    })),
    pageParams: pages.map(() => null),
  };
}

function seedMessageTimelineCache(
  channelId: string,
  data: MessageTimelineData
) {
  testQueryClient.setQueryData(
    getMessageTimelineQueryKey({ type: 'channel', id: channelId }),
    data
  );
}

function getMessageTimelineFromCache(
  channelId: string
): MessageTimelineData | undefined {
  return testQueryClient.getQueryData<MessageTimelineData>(
    getMessageTimelineQueryKey({ type: 'channel', id: channelId })
  );
}

function seedThreadRepliesCache(
  channelId: string,
  messageId: string,
  replies: Array<EntityMessage>
) {
  testQueryClient.setQueryData(
    getThreadRepliesQueryKey({ type: 'channel', id: channelId }, messageId),
    {
      root: createPaginatedMessage(messageId, '2024-01-01T00:00:00Z'),
      state: {
        root_id: messageId,
        user_id: 'user-1',
        created_at: '2024-01-01T00:00:00Z',
        updated_at: '2024-01-01T00:00:00Z',
        resolved: false,
      },
      replies,
    }
  );
}

function getThreadRepliesFromCache(channelId: string, messageId: string) {
  return testQueryClient.getQueryData<
    import('@service-storage/messages').MessageThread
  >(getThreadRepliesQueryKey({ type: 'channel', id: channelId }, messageId))
    ?.replies;
}

describe('channel optimistic cache regressions', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    testQueryClient = new QueryClient({
      defaultOptions: {
        queries: { retry: false },
        mutations: { retry: false },
      },
    });
  });

  afterEach(() => {
    testQueryClient.clear();
  });

  it('rolls back optimistic top-level inserts when only the paginated cache is warm', () => {
    seedMessageTimelineCache(
      'channel-1',
      createMessageTimelineData([
        [createPaginatedMessage('existing-msg', '2024-01-03T00:00:00.000Z')],
      ])
    );

    const context = optimisticInsertMessage({
      parent: { type: 'channel', id: 'channel-1' },
      optimisticId: 'optimistic-top-level',
      senderId: 'user-2',
      content: 'Top level optimistic message',
      attachments: [],
      mentions: [],
    });

    expect(
      getMessageTimelineFromCache('channel-1')?.pages[0].entries.flatMap(
        (entry) => (entry.type === 'message' ? [entry.message] : [])
      )[0].id
    ).toBe('optimistic-top-level');

    if (context) {
      rollbackInsertChannelMessage(
        { type: 'channel', id: 'channel-1' },
        context
      );
    }

    expect(
      getMessageTimelineFromCache('channel-1')?.pages[0].entries.flatMap(
        (entry) => (entry.type === 'message' ? [entry.message] : [])
      )
    ).toEqual([expect.objectContaining({ id: 'existing-msg' })]);
  });

  it('keeps local media metadata on optimistic top-level inserts', () => {
    seedMessageTimelineCache(
      'channel-1',
      createMessageTimelineData([
        [createPaginatedMessage('existing-msg', '2024-01-03T00:00:00.000Z')],
      ])
    );

    optimisticInsertMessage({
      parent: { type: 'channel', id: 'channel-1' },
      optimisticId: 'optimistic-top-level',
      senderId: 'user-2',
      content: 'Top level optimistic message',
      mentions: [],
      attachments: [
        {
          entity_id: 'static-file-1',
          entity_type: 'static/image',
          width: 300,
          height: 200,
        },
      ],
      optimisticAttachments: [
        {
          attachment: {
            entity_id: 'static-file-1',
            entity_type: 'static/image',
            width: 300,
            height: 200,
          },
          previewSrc: 'blob:local-preview',
        },
      ],
    });

    expect(
      getMessageTimelineFromCache('channel-1')?.pages[0].entries.flatMap(
        (entry) => (entry.type === 'message' ? [entry.message] : [])
      )[0].attachments[0]
    ).toEqual(
      expect.objectContaining({
        entity_id: 'static-file-1',
        entity_type: 'static/image',
        width: 300,
        height: 200,
        previewSrc: 'blob:local-preview',
      })
    );
  });

  it('rolls back optimistic thread replies when only the new caches are warm', () => {
    seedMessageTimelineCache(
      'channel-1',
      createMessageTimelineData([
        [createPaginatedMessage('parent-msg-id', '2024-01-03T00:00:00.000Z')],
      ])
    );
    seedThreadRepliesCache('channel-1', 'parent-msg-id', []);

    const context = optimisticInsertMessage({
      parent: { type: 'channel', id: 'channel-1' },
      optimisticId: 'optimistic-reply',
      senderId: 'user-2',
      content: 'Reply to rollback',
      attachments: [],
      mentions: [],
      thread_id: 'parent-msg-id',
    });

    expect(getThreadRepliesFromCache('channel-1', 'parent-msg-id')).toEqual([
      expect.objectContaining({ id: 'optimistic-reply' }),
    ]);

    if (context) {
      rollbackInsertChannelMessage(
        { type: 'channel', id: 'channel-1' },
        context
      );
    }

    expect(getThreadRepliesFromCache('channel-1', 'parent-msg-id')).toEqual([]);
    expect(
      getMessageTimelineFromCache('channel-1')?.pages[0].entries.flatMap(
        (entry) => (entry.type === 'message' ? [entry.message] : [])
      )[0].thread.preview
    ).toEqual([]);
  });

  it('restores optimistic add-reaction rollbacks from new caches without legacy data', () => {
    seedMessageTimelineCache(
      'channel-1',
      createMessageTimelineData([
        [
          createPaginatedMessage('parent-1', '2024-01-03T00:00:00.000Z', {
            thread: {
              preview: [
                createThreadReply('reply-1', '2024-01-03T01:00:00.000Z'),
              ],
              reply_count: 1,
              latest_reply_at: '2024-01-03T01:00:00.000Z',
            },
          }),
        ],
      ])
    );
    seedThreadRepliesCache('channel-1', 'parent-1', [
      createThreadReply('reply-1', '2024-01-03T01:00:00.000Z'),
    ]);

    const context = optimisticAddReaction({
      parent: { type: 'channel', id: 'channel-1' },
      userId: 'user-1',
      emoji: '👍',
      message_id: 'reply-1',
      currentReactions: [],
      threadId: 'parent-1',
    });

    if (context) {
      rollbackAddReaction({ type: 'channel', id: 'channel-1' }, context);
    }

    expect(
      getThreadRepliesFromCache('channel-1', 'parent-1')?.[0].reactions
    ).toEqual([]);
    expect(
      getMessageTimelineFromCache('channel-1')?.pages[0].entries.flatMap(
        (entry) => (entry.type === 'message' ? [entry.message] : [])
      )[0].thread.preview[0].reactions
    ).toEqual([]);
  });

  it('restores optimistic remove-reaction rollbacks from new caches without legacy data', () => {
    seedMessageTimelineCache(
      'channel-1',
      createMessageTimelineData([
        [
          createPaginatedMessage('parent-1', '2024-01-03T00:00:00.000Z', {
            thread: {
              preview: [
                createThreadReply('reply-1', '2024-01-03T01:00:00.000Z', {
                  reactions: [{ emoji: '👍', users: ['user-1'] }],
                }),
              ],
              reply_count: 1,
              latest_reply_at: '2024-01-03T01:00:00.000Z',
            },
          }),
        ],
      ])
    );
    seedThreadRepliesCache('channel-1', 'parent-1', [
      createThreadReply('reply-1', '2024-01-03T01:00:00.000Z', {
        reactions: [{ emoji: '👍', users: ['user-1'] }],
      }),
    ]);

    const context = optimisticRemoveReaction({
      parent: { type: 'channel', id: 'channel-1' },
      userId: 'user-1',
      emoji: '👍',
      message_id: 'reply-1',
      currentReactions: [{ emoji: '👍', users: ['user-1'] }],
      threadId: 'parent-1',
    });

    if (context) {
      rollbackRemoveReaction({ type: 'channel', id: 'channel-1' }, context);
    }

    expect(
      getThreadRepliesFromCache('channel-1', 'parent-1')?.[0].reactions
    ).toEqual([{ emoji: '👍', users: ['user-1'] }]);
    expect(
      getMessageTimelineFromCache('channel-1')?.pages[0].entries.flatMap(
        (entry) => (entry.type === 'message' ? [entry.message] : [])
      )[0].thread.preview[0].reactions
    ).toEqual([{ emoji: '👍', users: ['user-1'] }]);
  });

  it('rolls back optimistic top-level edits when only the paginated cache is warm', () => {
    seedMessageTimelineCache(
      'channel-1',
      createMessageTimelineData([
        [
          createPaginatedMessage('message-1', '2024-01-03T00:00:00.000Z', {
            content: 'Original body',
            detected_language: 'fr',
            attachments: [
              {
                id: 'attachment-1',
                entity_id: 'doc-1',
                entity_type: 'document',
                created_at: '2024-01-03T00:00:00.000Z',
              },
            ],
          }),
        ],
      ])
    );

    const context = optimisticUpdateMessage({
      parent: { type: 'channel', id: 'channel-1' },
      message_id: 'message-1',
      content: 'Edited body',
      attachment_ids_to_delete: ['attachment-1'],
    });

    expect(
      getMessageTimelineFromCache('channel-1')?.pages[0].entries.flatMap(
        (entry) => (entry.type === 'message' ? [entry.message] : [])
      )[0]
    ).toEqual(
      expect.objectContaining({
        content: 'Edited body',
        detected_language: null,
        attachments: [],
      })
    );

    if (context) {
      rollbackUpdateMessage({ type: 'channel', id: 'channel-1' }, context);
    }

    expect(
      getMessageTimelineFromCache('channel-1')?.pages[0].entries.flatMap(
        (entry) => (entry.type === 'message' ? [entry.message] : [])
      )[0]
    ).toEqual(
      expect.objectContaining({
        content: 'Original body',
        detected_language: 'fr',
        attachments: [
          expect.objectContaining({
            id: 'attachment-1',
            entity_id: 'doc-1',
          }),
        ],
      })
    );
  });

  it('rolls back optimistic thread reply edits when only the thread caches are warm', () => {
    seedMessageTimelineCache(
      'channel-1',
      createMessageTimelineData([
        [
          createPaginatedMessage('parent-1', '2024-01-03T00:00:00.000Z', {
            thread: {
              preview: [
                createThreadReply('reply-1', '2024-01-03T01:00:00.000Z', {
                  content: 'Original reply',
                  attachments: [
                    {
                      id: 'attachment-2',
                      entity_id: 'image-1',
                      entity_type: 'static_image',
                      created_at: '2024-01-03T01:00:00.000Z',
                    },
                  ],
                }),
              ],
              reply_count: 1,
              latest_reply_at: '2024-01-03T01:00:00.000Z',
            },
          }),
        ],
      ])
    );
    seedThreadRepliesCache('channel-1', 'parent-1', [
      createThreadReply('reply-1', '2024-01-03T01:00:00.000Z', {
        content: 'Original reply',
        attachments: [
          {
            id: 'attachment-2',
            entity_id: 'image-1',
            entity_type: 'static_image',
            created_at: '2024-01-03T01:00:00.000Z',
          },
        ],
      }),
    ]);

    const context = optimisticUpdateMessage({
      parent: { type: 'channel', id: 'channel-1' },
      message_id: 'reply-1',
      content: 'Edited reply',
      attachment_ids_to_delete: ['attachment-2'],
    });

    expect(getThreadRepliesFromCache('channel-1', 'parent-1')?.[0]).toEqual(
      expect.objectContaining({
        content: 'Edited reply',
        attachments: [],
      })
    );
    expect(
      getMessageTimelineFromCache('channel-1')?.pages[0].entries.flatMap(
        (entry) => (entry.type === 'message' ? [entry.message] : [])
      )[0].thread.preview[0]
    ).toEqual(
      expect.objectContaining({
        content: 'Edited reply',
        attachments: [],
      })
    );

    if (context) {
      rollbackUpdateMessage({ type: 'channel', id: 'channel-1' }, context);
    }

    expect(getThreadRepliesFromCache('channel-1', 'parent-1')?.[0]).toEqual(
      expect.objectContaining({
        content: 'Original reply',
        attachments: [
          expect.objectContaining({
            id: 'attachment-2',
            entity_id: 'image-1',
          }),
        ],
      })
    );
    expect(
      getMessageTimelineFromCache('channel-1')?.pages[0].entries.flatMap(
        (entry) => (entry.type === 'message' ? [entry.message] : [])
      )[0].thread.preview[0]
    ).toEqual(
      expect.objectContaining({
        content: 'Original reply',
        attachments: [
          expect.objectContaining({
            id: 'attachment-2',
            entity_id: 'image-1',
          }),
        ],
      })
    );
  });

  it('soft-deletes top-level messages with replies instead of removing them', () => {
    seedMessageTimelineCache(
      'channel-1',
      createMessageTimelineData([
        [
          createPaginatedMessage('parent-1', '2024-01-03T00:00:00.000Z', {
            thread: {
              preview: [
                createThreadReply('reply-1', '2024-01-03T01:00:00.000Z'),
                createThreadReply('reply-2', '2024-01-03T02:00:00.000Z'),
              ],
              reply_count: 2,
              latest_reply_at: '2024-01-03T02:00:00.000Z',
            },
          }),
        ],
      ])
    );
    seedThreadRepliesCache('channel-1', 'parent-1', [
      createThreadReply('reply-1', '2024-01-03T01:00:00.000Z'),
      createThreadReply('reply-2', '2024-01-03T02:00:00.000Z'),
    ]);

    const context = optimisticDeleteMessage({
      parent: { type: 'channel', id: 'channel-1' },
      message_id: 'parent-1',
    });

    const message = getMessageTimelineFromCache(
      'channel-1'
    )?.pages[0].entries.flatMap((entry) =>
      entry.type === 'message' ? [entry.message] : []
    )[0];
    expect(message?.id).toBe('parent-1');
    expect(message?.deleted_at).toBeTruthy();
    expect(message?.thread.preview).toHaveLength(2);
    expect(getThreadRepliesFromCache('channel-1', 'parent-1')).toHaveLength(2);

    if (context) {
      rollbackDeleteMessage({ type: 'channel', id: 'channel-1' }, context);
    }

    const restored = getMessageTimelineFromCache(
      'channel-1'
    )?.pages[0].entries.flatMap((entry) =>
      entry.type === 'message' ? [entry.message] : []
    )[0];
    expect(restored?.id).toBe('parent-1');
    expect(restored?.deleted_at).toBeFalsy();
    expect(restored?.thread.preview).toHaveLength(2);
  });

  it('removes top-level messages with no replies from caches on optimistic delete and restores them on rollback', () => {
    seedMessageTimelineCache(
      'channel-1',
      createMessageTimelineData([
        [
          createPaginatedMessage('parent-1', '2024-01-03T00:00:00.000Z'),
          createPaginatedMessage('parent-2', '2024-01-03T01:00:00.000Z'),
        ],
      ])
    );

    const context = optimisticDeleteMessage({
      parent: { type: 'channel', id: 'channel-1' },
      message_id: 'parent-1',
    });

    const itemsAfter =
      getMessageTimelineFromCache('channel-1')?.pages[0].entries.flatMap(
        (entry) => (entry.type === 'message' ? [entry.message] : [])
      ) ?? [];
    expect(itemsAfter.map((item) => item.id)).toEqual(['parent-2']);

    if (context) {
      rollbackDeleteMessage({ type: 'channel', id: 'channel-1' }, context);
    }

    const itemsRolledBack =
      getMessageTimelineFromCache('channel-1')?.pages[0].entries.flatMap(
        (entry) => (entry.type === 'message' ? [entry.message] : [])
      ) ?? [];
    expect(itemsRolledBack.map((item) => item.id)).toEqual([
      'parent-2',
      'parent-1',
    ]);
    expect(
      itemsRolledBack.find((item) => item.id === 'parent-1')?.deleted_at
    ).toBeFalsy();
  });

  it('removes thread replies from caches on optimistic delete and restores them on rollback', () => {
    seedMessageTimelineCache(
      'channel-1',
      createMessageTimelineData([
        [
          createPaginatedMessage('parent-1', '2024-01-03T00:00:00.000Z', {
            thread: {
              preview: [
                createThreadReply('reply-1', '2024-01-03T01:00:00.000Z'),
              ],
              reply_count: 1,
              latest_reply_at: '2024-01-03T01:00:00.000Z',
            },
          }),
        ],
      ])
    );
    seedThreadRepliesCache('channel-1', 'parent-1', [
      createThreadReply('reply-1', '2024-01-03T01:00:00.000Z'),
    ]);

    const context = optimisticDeleteMessage({
      parent: { type: 'channel', id: 'channel-1' },
      message_id: 'reply-1',
      threadId: 'parent-1',
    });

    expect(getThreadRepliesFromCache('channel-1', 'parent-1')).toEqual([]);
    expect(
      getMessageTimelineFromCache('channel-1')?.pages[0].entries.flatMap(
        (entry) => (entry.type === 'message' ? [entry.message] : [])
      )[0].thread.preview
    ).toEqual([]);

    if (context) {
      rollbackDeleteMessage({ type: 'channel', id: 'channel-1' }, context);
    }

    expect(getThreadRepliesFromCache('channel-1', 'parent-1')).toEqual([
      expect.objectContaining({ id: 'reply-1' }),
    ]);
    expect(
      getMessageTimelineFromCache('channel-1')?.pages[0].entries.flatMap(
        (entry) => (entry.type === 'message' ? [entry.message] : [])
      )[0].thread.preview
    ).toEqual([expect.objectContaining({ id: 'reply-1' })]);
  });

  it('preserves a prior deleted_at on rollback when only the by-ids cache is warm', () => {
    const previousDeletedAt = '2024-01-02T00:00:00.000Z';
    testQueryClient.setQueryData<MessageListItem[]>(
      messageKeys.messagesByIds({ type: 'channel', id: 'channel-1' }, [
        'parent-1',
      ]).queryKey,
      [
        createPaginatedMessage('parent-1', '2024-01-03T00:00:00.000Z', {
          deleted_at: previousDeletedAt,
          thread: {
            preview: [createThreadReply('reply-1', '2024-01-03T01:00:00.000Z')],
            reply_count: 1,
            latest_reply_at: '2024-01-03T01:00:00.000Z',
          },
        }),
      ]
    );

    const context = optimisticDeleteMessage({
      parent: { type: 'channel', id: 'channel-1' },
      message_id: 'parent-1',
    });

    const byIdsAfter = testQueryClient.getQueryData<MessageListItem[]>(
      messageKeys.messagesByIds({ type: 'channel', id: 'channel-1' }, [
        'parent-1',
      ]).queryKey
    );
    expect(byIdsAfter?.[0].deleted_at).toBeTruthy();
    expect(byIdsAfter?.[0].deleted_at).not.toBe(previousDeletedAt);

    if (context) {
      rollbackDeleteMessage({ type: 'channel', id: 'channel-1' }, context);
    }

    const byIdsRolledBack = testQueryClient.getQueryData<MessageListItem[]>(
      messageKeys.messagesByIds({ type: 'channel', id: 'channel-1' }, [
        'parent-1',
      ]).queryKey
    );
    expect(byIdsRolledBack?.[0].deleted_at).toBe(previousDeletedAt);
  });

  it('uses distinct query keys for target-message loads', () => {
    expect(
      getMessageTimelineQueryKey({ type: 'channel', id: 'channel-1' })
    ).not.toEqual(
      getMessageTimelineQueryKey(
        { type: 'channel', id: 'channel-1' },
        'message-42'
      )
    );
  });
});

describe('seedThreadRepliesFromMessageTimeline', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    testQueryClient = new QueryClient({
      defaultOptions: {
        queries: { retry: false },
        mutations: { retry: false },
      },
    });
  });

  afterEach(() => {
    testQueryClient.clear();
  });

  const parent = { type: 'channel', id: 'channel-1' } as const;

  it('seeds a thread from a cached root whose preview holds every reply', () => {
    const reply = createThreadReply('reply-1', '2024-01-01T00:01:00Z', {
      thread_id: 'msg-1',
    });
    seedMessageTimelineCache(
      parent.id,
      createMessageTimelineData([
        [
          createPaginatedMessage('msg-1', '2024-01-01T00:00:00Z', {
            thread: { preview: [reply], reply_count: 1, latest_reply_at: null },
          }),
        ],
      ])
    );

    seedThreadRepliesFromMessageTimeline(parent, 'msg-1');

    const thread = testQueryClient.getQueryData<MessageThread>(
      getThreadRepliesQueryKey(parent, 'msg-1')
    );
    expect(thread?.root.id).toBe('msg-1');
    expect(thread?.state.root_id).toBe('msg-1');
    expect(thread?.replies).toEqual([reply]);
  });

  it('leaves the cache alone when the preview is partial, the root is unknown, or a thread is already cached', () => {
    seedMessageTimelineCache(
      parent.id,
      createMessageTimelineData([
        [
          createPaginatedMessage('msg-1', '2024-01-01T00:00:00Z', {
            thread: { preview: [], reply_count: 4, latest_reply_at: null },
          }),
        ],
      ])
    );

    seedThreadRepliesFromMessageTimeline(parent, 'msg-1');
    seedThreadRepliesFromMessageTimeline(parent, 'msg-2');

    expect(getThreadRepliesFromCache(parent.id, 'msg-1')).toBe(undefined);
    expect(getThreadRepliesFromCache(parent.id, 'msg-2')).toBe(undefined);

    const cached = createThreadReply('reply-9', '2024-01-01T00:02:00Z', {
      thread_id: 'msg-3',
    });
    seedThreadRepliesCache(parent.id, 'msg-3', [cached]);
    seedMessageTimelineCache(
      parent.id,
      createMessageTimelineData([
        [createPaginatedMessage('msg-3', '2024-01-01T00:00:00Z')],
      ])
    );
    seedThreadRepliesFromMessageTimeline(parent, 'msg-3');

    expect(getThreadRepliesFromCache(parent.id, 'msg-3')).toEqual([cached]);
  });
});

it('removes an empty project discussion root and restores it on failed deletion', () => {
  const parent = { type: 'initiative' as const, id: 'project-1' };
  const root = {
    ...createPaginatedMessage('root', '2026-09-22T12:00:00Z'),
    parent,
  };
  const key = messageKeys.messages(parent, null).queryKey;
  testQueryClient.setQueryData<MessageTimelineData>(key, {
    pages: [
      {
        entries: [{ type: 'message', message: root }],
        next_cursor: null,
        previous_cursor: null,
      },
    ],
    pageParams: [null],
  });
  const context = optimisticDeleteMessage({ parent, message_id: 'root' });
  expect(
    testQueryClient.getQueryData<MessageTimelineData>(key)?.pages[0].entries
  ).toEqual([]);
  expect(context).toBeDefined();
  rollbackDeleteMessage(parent, context!);
  expect(
    testQueryClient
      .getQueryData<MessageTimelineData>(key)
      ?.pages[0].entries.flatMap((entry) =>
        entry.type === 'message' ? [entry.message] : []
      )[0].deleted_at
  ).toBeFalsy();
});
