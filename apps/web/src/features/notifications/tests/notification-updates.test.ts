import { refreshEmailFollowup } from '@queries/reminders/email-refresh';
import { beforeEach, expect, it, vi } from 'vitest';
import type { UnifiedNotification } from '../types';
import { handleNotificationUpdate } from '../use-notification-updates';

vi.mock('@queries/client', () => ({
  queryClient: { invalidateQueries: vi.fn() },
}));
vi.mock('@queries/email/link', () => ({ invalidateEmailLinks: vi.fn() }));
vi.mock('@queries/reminders/email-refresh', () => ({
  refreshEmailFollowup: vi.fn().mockResolvedValue(undefined),
}));
vi.mock('@queries/notification/user-notifications', () => ({
  invalidateEntityNotifications: vi.fn(),
}));

beforeEach(() => vi.clearAllMocks());

it('refreshes the computers and runtimes on a computer setup notification', async () => {
  const { queryClient } = await import('@queries/client');
  const { computerKeys } = await import('@queries/computers/keys');
  const { harnessKeys } = await import('@queries/harnesses/keys');
  const notification: UnifiedNotification = {
    id: 'setup-1',
    entity_id: 'team-1',
    entity_type: 'team',
    created_at: '2026-11-13T09:00:00Z',
    updated_at: '2026-11-13T09:00:00Z',
    state: 'unseen',
    sent: true,
    notification_event_type: 'computer_setup',
    notification_metadata: {
      tag: 'computer_setup',
      content: {
        computerId: 'computer-1',
        harnessId: 'harness-1',
        computerName: "Maya's Agent Box",
        outcome: { kind: 'ready' },
      },
    },
  };

  handleNotificationUpdate(notification);

  expect(queryClient.invalidateQueries).toHaveBeenCalledWith({
    queryKey: computerKeys.list.queryKey,
  });
  expect(queryClient.invalidateQueries).toHaveBeenCalledWith({
    queryKey: harnessKeys.list.queryKey,
  });
});

it.each([undefined, 'thread-1'])(
  'refreshes the notifications of the reaction thread (threadId: %s)',
  async (threadId) => {
    const { invalidateEntityNotifications } = await import(
      '@queries/notification/user-notifications'
    );
    const notification: UnifiedNotification = {
      id: 'reaction-1',
      entity_id: 'channel-1',
      entity_type: 'channel',
      created_at: '2026-09-28T12:00:00Z',
      updated_at: '2026-09-28T12:00:00Z',
      state: 'unseen',
      sent: true,
      notification_event_type: 'channel_message_reaction',
      notification_metadata: {
        tag: 'channel_message_reaction',
        content: {
          messageId: 'message-1',
          threadId,
          emoji: '👍',
          messageContent: 'A message',
          channelType: 'public',
        },
      },
    };

    handleNotificationUpdate(notification);

    expect(vi.mocked(invalidateEntityNotifications).mock.calls).toEqual([
      ['channel-1'],
      [threadId ?? 'message-1'],
    ]);
  }
);

it.each(['email_thread', 'document'] as const)(
  'refreshes reminder membership and inbox state only for email reminders (%s)',
  (entityType) => {
    const notification: UnifiedNotification = {
      id: 'reminder-1',
      entity_id: 'thread-1',
      entity_type: entityType,
      created_at: '2026-10-06T20:19:46Z',
      updated_at: '2026-10-06T20:19:46Z',
      state: 'unseen',
      sent: true,
      notification_event_type: 'reminder',
      notification_metadata: {
        tag: 'reminder',
        content: { reminderId: 'reminder-1', description: 'Follow up' },
      },
    };

    handleNotificationUpdate(notification);

    if (entityType === 'email_thread') {
      expect(refreshEmailFollowup).toHaveBeenCalledExactlyOnceWith('thread-1');
    } else {
      expect(refreshEmailFollowup).not.toHaveBeenCalled();
    }
  }
);

it.each(['entity_access_requested', 'entity_access_granted'] as const)(
  'reads nothing for a %s notification: its access_requests_changed push does',
  async (tag) => {
    const { queryClient } = await import('@queries/client');
    const notification = {
      id: 'access-1',
      entity_id: '0198a805-3e22-75b2-97eb-d9c6b91accb0',
      entity_type: 'document',
      created_at: '2026-11-13T09:00:00Z',
      updated_at: '2026-11-13T09:00:00Z',
      state: 'unseen',
      sent: true,
      notification_event_type: tag,
      notification_metadata: { tag },
    } as unknown as UnifiedNotification;

    handleNotificationUpdate(notification);

    expect(queryClient.invalidateQueries).not.toHaveBeenCalled();
  }
);

it('refreshes both lists of agent access states on a new password access request', async () => {
  const { queryClient } = await import('@queries/client');
  const { passwordKeys } = await import('../../passwords/queries/keys');
  const notification: UnifiedNotification = {
    id: 'password-request-1',
    entity_id: 'team-1',
    entity_type: 'team',
    created_at: '2026-12-04T09:00:00Z',
    updated_at: '2026-12-04T09:00:00Z',
    state: 'unseen',
    sent: true,
    notification_event_type: 'password_access_requested',
    notification_metadata: {
      tag: 'password_access_requested',
      content: {
        requestId: 'request-1',
        teamId: 'team-1',
        itemId: 'item-1',
        itemName: 'Deploy login',
      },
    },
  };

  handleNotificationUpdate(notification);

  expect(vi.mocked(queryClient.invalidateQueries).mock.calls).toEqual([
    [{ queryKey: passwordKeys.agentRequests._def }],
    [{ queryKey: passwordKeys.agentAccess._def }],
  ]);
});
