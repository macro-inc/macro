import type { UnifiedNotification } from '@notifications/types';
import { expect, it } from 'vitest';
import type { NotificationInboxRow } from '../context/notifications-inbox-context';
import { previewTargetFor } from './inbox-preview-target';

function mention(id: string, channelName: string): UnifiedNotification {
  return {
    id,
    entity_type: 'channel',
    entity_id: 'channel-1',
    notification_event_type: 'channel_mention',
    notification_metadata: {
      tag: 'channel_mention',
      content: {
        channelName,
        channelType: 'team',
        messageId: `${id}-message`,
        messageContent: 'Synthetic message',
      },
    },
    created_at: '2026-11-13T00:00:00Z',
    updated_at: '2026-11-13T00:00:00Z',
    sent: true,
    state: 'unseen',
  };
}

it('names a previewed channel as the notification it shows names the channel', () => {
  const newest = mention('newest', 'customer-feedback');
  const older = mention('older', 'customer-notes');
  const row: NotificationInboxRow = {
    id: 'channel:channel-1',
    type: 'channel_mention',
    alsoListedAs: [],
    revision: 'rev-1',
    latestAt: 2,
    unseen: true,
    count: 2,
    actions: [{ kind: 'open' }],
    content: {
      entity: {
        type: 'channel',
        id: 'channel-1',
        name: 'customer-feedback',
        ownerId: 'owner',
        channelType: 'team',
      },
      notifications: [newest, older],
    },
  };

  expect(previewTargetFor(row)).toMatchObject({
    blockType: 'channel',
    blockId: 'channel-1',
    fallbackName: 'customer-feedback',
  });
  expect(previewTargetFor(row, older)?.fallbackName).toBe('customer-notes');
});
