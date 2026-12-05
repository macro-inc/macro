import type { EntityData, Notification } from '@entity';
import { expect, it } from 'vitest';
import {
  itemContent,
  notifiedAttachments,
  onlyAttachmentsSummary,
  replyCardContent,
} from './utils';

it.each(['view', 'comment', 'edit'] as const)(
  'shows readable %s request and grant previews without a text field',
  (accessLevel) => {
    const entity: EntityData = {
      type: 'document',
      id: 'document',
      name: 'Private document',
      ownerId: 'owner',
    };
    const base = {
      id: 'notification',
      entity_id: entity.id,
      entity_type: 'document' as const,
      created_at: '2026-10-15T00:00:00Z',
      updated_at: '2026-10-15T00:00:00Z',
      sent: true,
      state: 'unseen' as const,
    };
    const content = {
      requestId: 'request',
      revision: 1,
      entityName: entity.name,
      accessLevel,
    };
    const requested: Notification = {
      ...base,
      notification_event_type: 'entity_access_requested',
      notification_metadata: { tag: 'entity_access_requested', content },
    };
    const granted: Notification = {
      ...base,
      notification_event_type: 'entity_access_granted',
      notification_metadata: { tag: 'entity_access_granted', content },
    };
    expect(itemContent(entity, requested)).toBe(
      `Requested ${accessLevel} access`
    );
    expect(itemContent(entity, granted)).toBe(
      `Granted you ${accessLevel} access`
    );
  }
);

it('shows what a ping says, not the linked channel message', () => {
  const entity = {
    type: 'channel',
    id: 'channel',
    name: 'Deploys',
    ownerId: 'owner',
    latestRootMessage: { content: 'Someone else wrote this' },
  } as EntityData;
  const notification: Notification = {
    id: 'notification',
    entity_id: entity.id,
    entity_type: 'channel',
    created_at: '2026-11-09T00:00:00Z',
    updated_at: '2026-11-09T00:00:00Z',
    sent: true,
    state: 'unseen',
    notification_event_type: 'ping',
    notification_metadata: {
      tag: 'ping',
      content: { body: 'All 3 services are live.' },
    },
  };
  expect(itemContent(entity, notification)).toBe('All 3 services are live.');
});

/** A quote of another message, as a reply opens with it. */
const QUOTE =
  '<m-reply-target>{"parent":{"type":"channel","id":"channel"},"targetMessageId":"root","targetThreadId":"root","displayText":"Ship Friday?","senderId":"Ana"}</m-reply-target>\n\n';

it("shows a reply's own words without the quotes it opens with", () => {
  expect(replyCardContent({ messageContent: `${QUOTE}${QUOTE}On it` })).toEqual(
    { content: 'On it', isAttachmentSummary: false }
  );
});

it('says what a reply of only attachments sent', () => {
  const summary = (reply: Parameters<typeof replyCardContent>[0]) =>
    replyCardContent(reply).content;
  expect(
    summary({ messageContent: QUOTE, attachmentKinds: ['image', 'image'] })
  ).toBe('sent 2 images');
  expect(summary({ messageContent: '', attachmentKinds: ['file'] })).toBe(
    'sent a file'
  );
  // Stored before notifications recorded kinds.
  expect(summary({ messageContent: QUOTE, hasAttachments: true })).toBe(
    'sent an attachment'
  );
  // Stored before notifications said: an empty message has an attachment.
  expect(summary({ messageContent: '' })).toBe('sent an attachment');
});

it('claims no attachment for a reply of only quotes', () => {
  for (const reply of [
    { messageContent: QUOTE },
    { messageContent: QUOTE, attachmentKinds: [] },
  ]) {
    expect(replyCardContent(reply)).toEqual({
      content: '',
      isAttachmentSummary: false,
    });
  }
});

it('shows a message naming a document without the quote it opens with', () => {
  const entity: EntityData = {
    type: 'document',
    id: 'document',
    name: 'Launch plan',
    ownerId: 'owner',
  };
  const notification: Notification = {
    id: 'notification',
    entity_id: entity.id,
    entity_type: 'document',
    created_at: '2026-12-03T00:00:00Z',
    updated_at: '2026-12-03T00:00:00Z',
    sent: true,
    state: 'unseen',
    notification_event_type: 'document_mention',
    notification_metadata: {
      tag: 'document_mention',
      content: {
        channelType: 'public',
        documentName: entity.name,
        owner: 'owner',
        messageId: 'message',
        messageContent: `${QUOTE}Here is the plan`,
      },
    },
  };
  expect(itemContent(entity, notification)).toBe('Here is the plan');
});

it('reads attachments only from a notification about the same message', () => {
  const notification = (
    content: { hasAttachments?: boolean; attachmentKinds?: ['video'] } = {}
  ): Notification => ({
    id: 'notification',
    entity_id: 'channel',
    entity_type: 'channel',
    created_at: '2026-12-03T00:00:00Z',
    updated_at: '2026-12-03T00:00:00Z',
    sent: true,
    state: 'unseen',
    notification_event_type: 'channel_message_send',
    notification_metadata: {
      tag: 'channel_message_send',
      content: {
        channelType: 'public',
        sender: 'sender',
        messageId: 'message',
        messageContent: QUOTE,
        ...content,
      },
    },
  });
  const video = notification({
    hasAttachments: true,
    attachmentKinds: ['video'],
  });
  expect(notifiedAttachments('message', video)).toEqual({
    hasAttachments: true,
    attachmentKinds: ['video'],
  });
  expect(notifiedAttachments('another', video)).toBeUndefined();
  expect(notifiedAttachments('message')).toBeUndefined();
});

it('says what a channel message sent only when it sent something', () => {
  // The notification about the message says what it attached.
  expect(
    onlyAttachmentsSummary('', {
      messageContent: QUOTE,
      attachmentKinds: ['image'],
    })
  ).toBe('sent an image');
  expect(
    onlyAttachmentsSummary('', {
      messageContent: '',
      attachmentKinds: ['image', 'voiceMemo'],
    })
  ).toBe('sent 2 attachments');
  expect(
    onlyAttachmentsSummary('', { messageContent: QUOTE, attachmentKinds: [] })
  ).toBeUndefined();
  // Stored before notifications said what, or whether: only a message with
  // no text at all, not even a quote, needed one.
  expect(
    onlyAttachmentsSummary('', { messageContent: QUOTE, hasAttachments: true })
  ).toBe('sent an attachment');
  expect(onlyAttachmentsSummary('', { messageContent: '' })).toBe(
    'sent an attachment'
  );
  expect(
    onlyAttachmentsSummary('', { messageContent: QUOTE })
  ).toBeUndefined();
  expect(
    onlyAttachmentsSummary('On it', {
      messageContent: `${QUOTE}On it`,
      attachmentKinds: ['image'],
    })
  ).toBeUndefined();
  expect(onlyAttachmentsSummary('', undefined)).toBeUndefined();
});
