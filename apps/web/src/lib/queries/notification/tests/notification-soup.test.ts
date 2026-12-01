import type { UnifiedNotification } from '@notifications/types';
import { insertIntoMissingSoupFeeds } from '@queries/soup/graphql/feed-inserts';
import { bumpSoupEntityNotifiedAt } from '@queries/soup/normalized-cache';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { updateSoupForNotification } from '../notification-soup';

vi.mock('@queries/soup/normalized-cache', () => ({
  bumpSoupEntityNotifiedAt: vi.fn(),
}));
vi.mock('@queries/soup/graphql/feed-inserts', () => ({
  insertIntoMissingSoupFeeds: vi.fn(async () => undefined),
}));

const mockBumpNotifiedAt = vi.mocked(bumpSoupEntityNotifiedAt);
const mockInsert = vi.mocked(insertIntoMissingSoupFeeds);

function createMockNotification(
  overrides: Partial<UnifiedNotification> = {}
): UnifiedNotification {
  return {
    id: 'notification-1',
    entity_id: 'entity-1',
    entity_type: 'document',
    created_at: '2024-01-01T00:00:00.000Z',
    updated_at: '2024-01-01T00:00:00.000Z',
    viewed_at: null,
    deleted_at: null,
    state: 'unseen',
    sent: true,
    notification_event_type: 'item_shared_user',
    notification_metadata: {
      tag: 'item_shared_user',
      content: {
        sharedBy: 'user-1',
        permissionLevel: 'editor',
      },
    },
    ...overrides,
  } as UnifiedNotification;
}

describe('updateSoupForNotification', () => {
  beforeEach(() => vi.clearAllMocks());

  it('raises the notified floor and inserts the row into notified feeds', () => {
    updateSoupForNotification(createMockNotification());

    expect(mockBumpNotifiedAt).toHaveBeenCalledExactlyOnceWith(
      'entity-1',
      '2024-01-01T00:00:00.000Z'
    );
    expect(mockInsert).toHaveBeenCalledExactlyOnceWith(
      'document',
      'entity-1',
      'notified_at',
      expect.objectContaining({ notificationId: 'notification-1' })
    );
  });

  it('inserts a done notification without listing it on the row', () => {
    updateSoupForNotification(createMockNotification({ state: 'done' }));

    expect(mockInsert).toHaveBeenCalledExactlyOnceWith(
      'document',
      'entity-1',
      'notified_at',
      expect.objectContaining({ notificationId: undefined })
    );
  });

  it('stamps the thread row for a thread-scoped channel notification', () => {
    updateSoupForNotification(
      createMockNotification({
        entity_type: 'channel',
        entity_id: 'channel-1',
        notification_event_type: 'channel_mention',
        notification_metadata: {
          tag: 'channel_mention',
          content: {
            messageContent: 'hey @you',
            messageId: 'msg-1',
            threadId: 'thread-1',
          },
        },
      } as unknown as Partial<UnifiedNotification>)
    );

    // The notification belongs to the thread row, which is what the inbox's
    // notified_at order keys on.
    expect(mockBumpNotifiedAt).toHaveBeenCalledExactlyOnceWith(
      'thread-1',
      '2024-01-01T00:00:00.000Z'
    );
    expect(mockInsert).not.toHaveBeenCalled();
  });

  it.each([undefined, 'thread-1'])(
    'stamps the inbox row of a reaction (threadId: %s)',
    (threadId) => {
      updateSoupForNotification(
        createMockNotification({
          entity_type: 'channel',
          entity_id: 'channel-1',
          notification_event_type: 'channel_message_reaction',
          notification_metadata: {
            tag: 'channel_message_reaction',
            content: {
              messageId: 'message-1',
              threadId,
              messageContent: 'A message',
              emoji: '👍',
              channelType: 'public',
            },
          },
        })
      );

      expect(mockBumpNotifiedAt).toHaveBeenCalledExactlyOnceWith(
        threadId ?? 'message-1',
        '2024-01-01T00:00:00.000Z'
      );
    }
  );

  it('skips the floor when the notification has no created_at', () => {
    updateSoupForNotification(
      createMockNotification({ created_at: undefined })
    );

    expect(mockBumpNotifiedAt).not.toHaveBeenCalled();
    expect(mockInsert).toHaveBeenCalledOnce();
  });

  it.each(['user', 'database'] as const)(
    'skips the Soup update for %s entities',
    (entityType) => {
      updateSoupForNotification(
        createMockNotification({ entity_type: entityType })
      );

      expect(mockBumpNotifiedAt).not.toHaveBeenCalled();
      expect(mockInsert).not.toHaveBeenCalled();
    }
  );
});
