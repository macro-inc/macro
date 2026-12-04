import { describe, expect, it } from 'vitest';
import {
  getNotificationAgentSender,
  getNotificationUserSenderId,
} from '../notification-sender';
import type { UnifiedNotification } from '../types';

const manual = (content: Record<string, unknown>, senderId: string | null) =>
  ({
    id: 'n',
    entity_type: 'document',
    entity_id: 'task',
    sender_id: senderId,
    notification_metadata: { tag: 'ping', content },
  }) as unknown as UnifiedNotification;

describe('who a ping is from', () => {
  it('is its agent alone when an agent sent it for a user', () => {
    const ping = manual(
      { body: 'Deploy finished', agent: { id: 'bot', name: 'Scout' } },
      'macro|ana@example.com'
    );
    expect(getNotificationAgentSender(ping)).toEqual({
      name: 'Scout',
      avatarUrl: undefined,
    });
    expect(getNotificationUserSenderId(ping)).toBeUndefined();
  });

  it('is the sending user when no agent sent it', () => {
    const ping = manual({ body: 'Invoice sent' }, 'macro|ana@example.com');
    expect(getNotificationAgentSender(ping)).toBeUndefined();
    expect(getNotificationUserSenderId(ping)).toBe('macro|ana@example.com');
  });

  it('is nobody when people notify themselves without an agent', () => {
    expect(
      getNotificationUserSenderId(manual({ body: 'Reminder to self' }, null))
    ).toBeUndefined();
  });

  it('leaves other kinds with their sender', () => {
    const comment = {
      id: 'n',
      sender_id: 'macro|ana@example.com',
      notification_metadata: { tag: 'commented_on_document', content: {} },
    } as unknown as UnifiedNotification;
    expect(getNotificationUserSenderId(comment)).toBe('macro|ana@example.com');
  });
});

describe('who a shared read notice is from', () => {
  it('is the owner’s own agent when it has no sender', () => {
    const notice = {
      id: 'n',
      sender_id: null,
      notification_metadata: {
        tag: 'artifact_shared_read_waiting',
        content: {
          artifactName: 'Quotas',
          reads: ['quotas'],
          senderDisplayName: 'Your agent',
        },
      },
    } as unknown as UnifiedNotification;
    expect(getNotificationAgentSender(notice)).toEqual({
      name: 'Your agent',
      avatarUrl: undefined,
    });
  });
});
