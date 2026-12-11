import { scopeChannelNotificationsForEntity } from '@app/features/soup/entity-notifications';
import type { ChannelListNotificationFieldsFragment } from '@service-storage/graphql/generated/graphql';
import { describe, expect, it } from 'vitest';
import { mapGraphqlNotification } from './map-notification';

it.each(['view', 'comment', 'edit'] as const)(
  'preserves %s access on request and grant notifications',
  async (level) => {
    const base = {
      __typename: 'GraphqlNotification' as const,
      id: 'access-notification',
      entityId: 'document',
      entityType: 'DOCUMENT' as const,
      targetEntityType: 'DOCUMENT' as const,
      state: 'UNSEEN' as const,
      sent: true,
      senderId: 'owner',
      viewedAt: null,
      createdAt: '2026-10-15T10:00:00Z',
      updatedAt: '2026-10-15T10:00:00Z',
    };
    const requested = mapGraphqlNotification({
      ...base,
      eventType: 'entity_access_requested',
      metadata: {
        __typename: 'GraphqlEntityAccessRequestedMetadata',
        entityAccessRequestedRequestId: 'request',
        entityAccessRequestedRevision: 1,
        entityAccessRequestedEntityName: 'Private document',
        entityAccessRequestedFileType: 'md',
        entityAccessRequestedAccessLevel: level,
      },
    });
    const granted = mapGraphqlNotification({
      ...base,
      eventType: 'entity_access_granted',
      metadata: {
        __typename: 'GraphqlEntityAccessGrantedMetadata',
        entityAccessGrantedRequestId: 'request',
        entityAccessGrantedRevision: 2,
        entityAccessGrantedEntityName: 'Private document',
        entityAccessGrantedFileType: 'md',
        entityAccessGrantedAccessLevel: level,
      },
    });
    expect(requested.notification_metadata).toMatchObject({
      tag: 'entity_access_requested',
      content: { accessLevel: level },
    });
    expect(granted.notification_metadata).toMatchObject({
      tag: 'entity_access_granted',
      content: { accessLevel: level },
    });
  }
);

it('preserves the scheduled occurrence identity on reminder notifications', async () => {
  const mapped = mapGraphqlNotification({
    __typename: 'GraphqlNotification',
    id: 'notification-1',
    entityId: 'thread-1',
    entityType: 'EMAIL_THREAD',
    targetEntityType: 'EMAIL_THREAD',
    eventType: 'reminder',
    state: 'UNSEEN',
    sent: true,
    senderId: null,
    viewedAt: null,
    createdAt: '2026-09-21T10:00:00Z',
    updatedAt: '2026-09-21T10:00:00Z',
    metadata: {
      __typename: 'GraphqlReminderMetadata',
      reminderReminderId: 'reminder-1',
      reminderDescription: 'Follow up',
      reminderScheduledFor: '2026-09-21T10:00:00Z',
    },
  });
  expect(mapped.entity_type).toBe('email_thread');
  expect(mapped.entity_id).toBe('thread-1');
  expect(mapped.notification_metadata).toEqual({
    tag: 'reminder',
    content: {
      reminderId: 'reminder-1',
      description: 'Follow up',
      scheduledFor: '2026-09-21T10:00:00Z',
    },
  });
});

describe('legacy channel list notifications', () => {
  const notification = (
    metadata: ChannelListNotificationFieldsFragment['metadata']
  ): ChannelListNotificationFieldsFragment => ({
    __typename: 'GraphqlNotification',
    id: 'notification',
    eventType: 'channel_message_send',
    entityId: 'channel',
    entityType: 'CHANNEL',
    targetEntityType: 'CHANNEL',
    state: 'UNSEEN',
    sent: true,
    senderId: 'sender',
    createdAt: '2026-01-01T00:00:00Z',
    updatedAt: '2026-01-01T00:00:00Z',
    viewedAt: null,
    metadata,
  });

  it('maps unread sends without inventing missing presentation content', async () => {
    const mapped = mapGraphqlNotification(
      notification({
        __typename: 'GraphqlChannelMessageSendMetadata',
        channelMessageSendSender: 'sender',
        channelMessageSendMessageId: 'message',
        channelMessageSendChannelType: 'PRIVATE',
      })
    );
    expect(mapped).toMatchObject({
      id: 'notification',
      entity_id: 'channel',
      entity_type: 'channel',
      state: 'unseen',
      sender_id: 'sender',
      notification_metadata: {
        tag: 'channel_message_send',
        content: {
          messageId: 'message',
          channelType: 'private',
          sender: 'sender',
        },
      },
    });
    expect(mapped.notification_metadata.content).not.toHaveProperty(
      'messageContent',
      ''
    );
    expect(mapped.notification_metadata.content).toHaveProperty(
      'messageContent',
      undefined
    );
    expect(
      mapGraphqlNotification({
        ...notification({
          __typename: 'GraphqlChannelMessageSendMetadata',
          channelMessageSendSender: 'sender',
          channelMessageSendMessageId: 'message',
          channelMessageSendChannelType: 'PRIVATE',
        }),
        state: 'SEEN',
        viewedAt: '2026-01-02T00:00:00Z',
      })
    ).toMatchObject({ state: 'seen', viewed_at: '2026-01-02T00:00:00Z' });
  });

  it('spells a direct message the way notification checks read it', async () => {
    const mapped = mapGraphqlNotification(
      notification({
        __typename: 'GraphqlChannelMessageReactionMetadata',
        channelMessageReactionMessageId: 'message',
        channelMessageReactionThreadId: null,
        channelMessageReactionMessageContent: 'Ship it',
        channelMessageReactionEmoji: '❤️',
        channelMessageReactionChannelType: 'DIRECT_MESSAGE',
        channelMessageReactionChannelName: 'Ada',
        channelMessageReactionSenderProfilePictureUrl: null,
      })
    );
    expect(mapped.notification_metadata).toMatchObject({
      tag: 'channel_message_reaction',
      content: { channelType: 'directMessage' },
    });
  });

  it('reads a channel kind it does not know as a named channel', async () => {
    const mapped = mapGraphqlNotification(
      notification({
        __typename: 'GraphqlChannelMessageSendMetadata',
        channelMessageSendSender: 'sender',
        channelMessageSendMessageId: 'message',
        channelMessageSendChannelType: 'FUTURE_KIND' as never,
      })
    );
    expect(mapped.notification_metadata).toMatchObject({
      tag: 'channel_message_send',
      content: { channelType: 'public' },
    });
  });

  it('preserves mention and reply thread membership and message targets', async () => {
    const mapped = [
      notification({
        __typename: 'GraphqlChannelMessageSendMetadata',
        channelMessageSendSender: 'sender',
        channelMessageSendMessageId: 'top-level',
        channelMessageSendChannelType: 'PRIVATE',
      }),
      {
        ...notification({
          __typename: 'GraphqlChannelMentionMetadata',
          channelMentionMessageId: 'mention',
          channelMentionThreadId: 'thread',
          channelMentionMessageContent: 'Mention',
          channelMentionChannelType: 'PRIVATE',
        }),
        id: 'mention-notification',
        eventType: 'channel_mention',
      },
      {
        ...notification({
          __typename: 'GraphqlChannelReplyMetadata',
          channelReplyMessageId: 'reply',
          channelReplyThreadId: 'thread',
          channelReplyMessageContent: 'Reply',
          channelReplyChannelType: 'PRIVATE',
          channelReplyUserId: 'sender',
          channelReplyThreadParentSenderId: 'parent-sender',
        }),
        id: 'reply-notification',
        eventType: 'channel_message_reply',
      },
    ].map(mapGraphqlNotification);
    expect(
      scopeChannelNotificationsForEntity({ type: 'channel' }, mapped).map(
        (n) => n.id
      )
    ).toEqual(['notification']);
    expect(
      scopeChannelNotificationsForEntity(
        { type: 'channel_thread', messageId: 'thread' },
        mapped
      ).map((n) => n.id)
    ).toEqual(['mention-notification', 'reply-notification']);
    expect(mapped[1].notification_metadata).toMatchObject({
      tag: 'channel_mention',
      content: { messageId: 'mention', threadId: 'thread' },
    });
    expect(mapped[2].notification_metadata).toMatchObject({
      tag: 'channel_message_reply',
      content: { messageId: 'reply', threadId: 'thread' },
    });
  });
});

it('preserves canonical external chat identity and notification metadata through GraphQL', async () => {
  const mapped = mapGraphqlNotification({
    __typename: 'GraphqlNotification',
    id: 'notification',
    eventType: 'external_chat_message',
    entityId: 'chat-1',
    entityType: 'DOCUMENT',
    targetEntityType: 'EXTERNAL_CHAT',
    state: 'UNSEEN',
    sent: true,
    senderId: null,
    createdAt: '2026-10-21T10:00:00Z',
    updatedAt: '2026-10-21T10:00:00Z',
    viewedAt: null,
    metadata: {
      __typename: 'GraphqlExternalChatMessageMetadata',
      externalChatProvider: 'whatsapp',
      externalChatName: 'Design Crit',
      externalChatMessageId: 'message-1',
    },
  });
  expect(mapped).toMatchObject({
    entity_type: 'external_chat',
    entity_id: 'chat-1',
    notification_metadata: {
      tag: 'external_chat_message',
      content: {
        provider: 'whatsapp',
        chatName: 'Design Crit',
        messageId: 'message-1',
      },
    },
  });
});

it.each([
  ['APPROVED', 'approved'],
  ['CLAIMED', 'claimed'],
  ['FIRST_USED', 'first_used'],
] as const)(
  'maps an account manager notice at %s, sent by the agent',
  async (stage, expected) => {
    const mapped = mapGraphqlNotification({
      __typename: 'GraphqlNotification',
      id: 'notice',
      entityId: 'macro|agent@example.com',
      entityType: 'OUTSIDE_SOUP',
      targetEntityType: 'USER',
      eventType: 'account_manager_notice',
      state: 'UNSEEN',
      sent: true,
      senderId: 'macro|agent@example.com',
      viewedAt: null,
      createdAt: '2026-12-10T10:00:00Z',
      updatedAt: '2026-12-10T10:00:00Z',
      metadata: {
        __typename: 'GraphqlAccountManagerNoticeMetadata',
        accountManagerNoticeGrantId: 'grant-1',
        accountManagerNoticeStage: stage,
        accountManagerNoticeManagerName: null,
      },
    });

    expect(mapped.sender_id).toBe('macro|agent@example.com');
    expect(mapped.entity_type).toBe('user');
    expect(mapped.notification_metadata).toEqual({
      tag: 'account_manager_notice',
      content: { grantId: 'grant-1', stage: expected, managerName: null },
    });
  }
);
