import { createRoot } from 'solid-js';
import { expect, it, vi } from 'vitest';
import type { UnifiedNotification } from '../../notifications/types';
import { createThreadContext, message, thread } from '../tests/fixtures';
import { refreshOnNewMail } from './new-mail-refresh';

function newEmail(threadId: string): UnifiedNotification {
  return {
    id: crypto.randomUUID(),
    entity_id: threadId,
    entity_type: 'email_thread',
    created_at: '2026-12-02T09:30:00Z',
    updated_at: '2026-12-02T09:30:00Z',
    state: 'unseen',
    sent: true,
    notification_event_type: 'new_email',
    notification_metadata: {
      tag: 'new_email',
      content: { threadId, snippet: '', subject: '', toEmail: '' },
    },
  };
}

it('reads the open thread again when new mail lands in it, and only then', () => {
  const listeners = new Set<(notification: UnifiedNotification) => void>();
  const refresh = vi.fn(async () => {});
  const source = createThreadContext({
    thread: () => thread([message('first')]),
    refresh,
  }).source;
  const dispose = createRoot((dispose) => {
    refreshOnNewMail(
      {
        subscribe: (listener) => {
          listeners.add(listener);
          return () => listeners.delete(listener);
        },
      },
      source
    );
    return dispose;
  });
  const deliver = (notification: UnifiedNotification) => {
    for (const listener of listeners) listener(notification);
  };

  deliver(newEmail('another-thread'));
  expect(refresh).not.toHaveBeenCalled();
  deliver(newEmail(source.id()));
  expect(refresh).toHaveBeenCalledOnce();

  dispose();
  expect(listeners.size).toBe(0);
});
