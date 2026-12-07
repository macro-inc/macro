import type { EntityData } from '@entity';
import type { UnifiedNotification } from '@notifications/types';
import { expect, it } from 'vitest';
import type { NotificationInboxRow } from '../context/notifications-inbox-context';
import { previewTargetFor } from './inbox-preview-target';

function message(
  channelName: string,
  channelType: 'team' | 'directMessage'
): UnifiedNotification {
  return {
    id: 'notification-1',
    entity_type: 'channel',
    entity_id: 'channel-1',
    notification_event_type: 'channel_message_send',
    notification_metadata: {
      tag: 'channel_message_send',
      content: {
        channelName,
        channelType,
        messageId: 'message-1',
        messageContent: 'Synthetic message',
      },
    },
    created_at: '2026-11-13T00:00:00Z',
    updated_at: '2026-11-13T00:00:00Z',
    sent: true,
    state: 'unseen',
  };
}

function row(
  entity: EntityData,
  notification: UnifiedNotification
): NotificationInboxRow {
  return {
    id: `row:${entity.id}`,
    type: 'channel_messages',
    alsoListedAs: [],
    revision: 'rev-1',
    latestAt: 1,
    unseen: true,
    count: 1,
    actions: [{ kind: 'open' }],
    content: { entity, notifications: [notification] },
  };
}

it("names a previewed direct message as its row does, for the reader's side", () => {
  const dm = row(
    {
      type: 'channel',
      id: 'channel-1',
      name: 'Ada',
      ownerId: 'owner',
      channelType: 'direct_message',
    },
    message('Viewer', 'directMessage')
  );
  expect(previewTargetFor(dm)).toMatchObject({
    blockType: 'channel',
    blockId: 'channel-1',
    fallbackName: 'Ada',
  });
});

it("names a previewed thread's channel as its notification does", () => {
  const thread = row(
    {
      type: 'channel_thread',
      id: 'root-1',
      name: 'Thread title',
      ownerId: 'owner',
      channelId: 'channel-1',
      messageId: 'root-1',
      threadId: 'root-1',
    } as EntityData,
    message('customer-feedback', 'team')
  );
  expect(previewTargetFor(thread)).toMatchObject({
    blockType: 'channel',
    blockId: 'channel-1',
    fallbackName: 'customer-feedback',
  });
});

function discussion(
  messageId: string,
  state: UnifiedNotification['state']
): UnifiedNotification {
  return {
    ...message('unused', 'team'),
    id: `notification-${messageId}`,
    entity_type: 'crm_contact',
    entity_id: 'contact-1',
    notification_event_type: 'crm_discussion',
    notification_metadata: {
      tag: 'crm_discussion',
      content: { messageId },
    },
    state,
  } as UnifiedNotification;
}

it("opens a chosen Discussion notification at its own message, even once it's done", () => {
  const done = discussion('message-done', 'done');
  const contact = row(
    {
      type: 'crm_contact',
      id: 'contact-1',
      name: 'Ada',
      ownerId: 'owner',
    } as EntityData,
    done
  );
  expect(previewTargetFor(contact, done)).toMatchObject({
    params: { comment_id: 'message-done' },
  });
  expect(previewTargetFor(contact)?.params).toBeUndefined();
});

it('previews a project comment at its discussion message, and a stacked one at its own', () => {
  const projectId = '01a1899a-b629-7e50-8e65-079fca623856';
  const comment = (id: string, messageId: string): UnifiedNotification => ({
    id,
    entity_type: 'initiative',
    entity_id: projectId,
    notification_event_type: 'initiative_discussion',
    notification_metadata: {
      tag: 'initiative_discussion',
      content: {
        projectName: 'Roadmap',
        owner: 'owner',
        reason: 'owner',
        messageId,
        threadId: messageId,
        text: 'Synthetic comment',
      },
    },
    created_at:
      id === 'newer' ? '2026-11-14T00:00:00Z' : '2026-11-13T00:00:00Z',
    updated_at: '2026-11-14T00:00:00Z',
    sent: true,
    state: 'unseen',
  });
  const newer = comment('newer', 'message-2');
  const older = comment('older', 'message-1');
  const project: NotificationInboxRow = {
    ...row(
      { type: 'initiative', id: projectId, name: 'Roadmap', ownerId: 'owner' },
      newer
    ),
    type: 'discussion_messages',
    content: {
      entity: {
        type: 'initiative',
        id: projectId,
        name: 'Roadmap',
        ownerId: 'owner',
      },
      notifications: [newer, older],
    },
  };
  expect(previewTargetFor(project)).toMatchObject({
    blockType: 'initiative',
    blockId: projectId,
    params: { section: 'overview', discussionId: 'message-2' },
  });
  expect(previewTargetFor(project, older)).toMatchObject({
    params: { section: 'overview', discussionId: 'message-1' },
  });
});
