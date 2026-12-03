import { describe, expect, it } from 'vitest';
import { getCrmDiscussionMessage } from './crm-discussion-notification';
import type { UnifiedNotification } from './types';

const notification = (
  tag: string,
  messageId: string,
  overrides: Partial<UnifiedNotification> = {}
) =>
  ({
    id: messageId,
    state: 'unseen',
    created_at: '2026-11-30T12:00:00Z',
    notification_metadata: { tag, content: { messageId } },
    ...overrides,
  }) as unknown as UnifiedNotification;

const row = (type: string, notifications: UnifiedNotification[]) => ({
  type,
  notifications: () => notifications,
});

describe('getCrmDiscussionMessage', () => {
  it('names the message of a record row’s newest Discussion notification, read or not', () => {
    expect(
      getCrmDiscussionMessage(
        row('crm_contact', [
          notification('crm_discussion', 'message-old', {
            created_at: '2026-11-29T12:00:00Z',
          }),
          notification('crm_discussion', 'message-new', { state: 'seen' }),
          notification('crm_discussion', 'message-done', {
            state: 'done',
            created_at: '2026-12-01T12:00:00Z',
          }),
        ])
      )
    ).toBe('message-new');
    expect(
      getCrmDiscussionMessage(
        row('crm_company', [notification('crm_discussion', 'message-1')])
      )
    ).toBe('message-1');
  });

  it('names nothing when the newest notification is another kind, or the row is no record', () => {
    expect(
      getCrmDiscussionMessage(
        row('crm_contact', [
          notification('crm_discussion', 'message-old', {
            created_at: '2026-11-29T12:00:00Z',
          }),
          notification('crm_email_sharing_changed', 'other'),
        ])
      )
    ).toBeUndefined();
    expect(
      getCrmDiscussionMessage(
        row('document', [notification('crm_discussion', 'message-1')])
      )
    ).toBeUndefined();
    expect(getCrmDiscussionMessage(row('crm_contact', []))).toBeUndefined();
  });
});
