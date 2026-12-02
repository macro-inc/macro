import { describe, expect, it, vi } from 'vitest';
import type { EmailEntity } from '../types/entity';
import type { Notification, WithNotification } from '../types/notification';
import { unreadFilterFn } from './filter';
import { isMentionsOnlyItem, isMutedItem } from './notification';

it('shows an unseen reminder dot on a read email without changing mailbox state', () => {
  let state = 'unseen';
  const email = {
    type: 'email',
    id: 'thread',
    isRead: true,
    notifications: () => [
      {
        entity_type: 'email_thread',
        notification_event_type: 'reminder',
        state,
      } as Notification,
    ],
  } as WithNotification<EmailEntity>;
  expect(unreadFilterFn(email)).toBe(true);
  expect(email.isRead).toBe(true);
  state = 'seen';
  expect(unreadFilterFn(email)).toBe(false);
  state = 'done';
  expect(unreadFilterFn(email)).toBe(false);
});

it('reads a GraphQL soup reminder array on a read email', () => {
  const email = {
    type: 'email',
    id: 'thread',
    isRead: true,
    notifications: [
      {
        entity_type: 'email_thread',
        notification_event_type: 'reminder',
        state: 'unseen',
      } as Notification,
    ],
  } as unknown as WithNotification<EmailEntity>;
  expect(unreadFilterFn(email)).toBe(true);
});

it('does not read notifications for an unread email', () => {
  const notifications = vi.fn((): Notification[] => []);
  const email = {
    type: 'email',
    id: 'thread',
    isRead: false,
    notifications,
  } as unknown as WithNotification<EmailEntity>;
  expect(unreadFilterFn(email)).toBe(true);
  expect(notifications).not.toHaveBeenCalled();
});

it('keeps ordinary new-mail dots tied to mailbox read state', () => {
  const email = {
    type: 'email',
    isRead: true,
    notifications: () => [
      {
        entity_type: 'email_thread',
        notification_event_type: 'new_email',
        state: 'unseen',
      } as Notification,
    ],
  } as WithNotification<EmailEntity>;
  expect(unreadFilterFn(email)).toBe(false);
  expect(unreadFilterFn({ ...email, isRead: false })).toBe(true);
});

const CHANNEL = { item_id: 'channel-one', item_type: 'channel' };

describe('item notification preferences', () => {
  it('treats a mentions-only channel as notifying, not muted', () => {
    const preferences = [{ ...CHANNEL, mentions_only: true }];
    expect(isMentionsOnlyItem(preferences, CHANNEL)).toBe(true);
    expect(isMutedItem(preferences, CHANNEL)).toBe(false);
  });

  it('treats a mute as muted, not mentions only', () => {
    const preferences = [{ ...CHANNEL, snoozed_until: null }];
    expect(isMutedItem(preferences, CHANNEL)).toBe(true);
    expect(isMentionsOnlyItem(preferences, CHANNEL)).toBe(false);
  });

  it('reports neither for other channels or an expired snooze', () => {
    const preferences = [
      { ...CHANNEL, snoozed_until: '2000-01-01T00:00:00Z' },
      { item_id: 'channel-two', item_type: 'channel', mentions_only: true },
    ];
    expect(isMutedItem(preferences, CHANNEL)).toBe(false);
    expect(isMentionsOnlyItem(preferences, CHANNEL)).toBe(false);
  });
});
