import type { SoupEntityActionGroup } from '@app/features/soup/createSoupEntityActions';
import type { UnifiedNotification } from '@notifications/types';
import { describe, expect, it, vi } from 'vitest';
import type {
  InboxRowMenu,
  NotificationInboxRow,
} from '../context/notifications-inbox-context';
import {
  type InboxMenuActions,
  type InboxMenuTarget,
  inboxMenuGroups,
} from './row-menu';

const notification = (id: string): UnifiedNotification => ({
  id,
  entity_id: 'doc-a',
  entity_type: 'document',
  state: 'unseen',
  notification_event_type: 'reminder',
  notification_metadata: {
    tag: 'reminder',
    content: { reminderId: id, description: 'Follow up' },
  },
  created_at: '2026-10-23T17:00:00Z',
  updated_at: '2026-10-23T17:00:00Z',
  viewed_at: null,
  sent: true,
});

const newest = notification('n-newest');
const older = notification('n-older');

const row = (
  overrides: Partial<NotificationInboxRow> = {}
): NotificationInboxRow => ({
  id: 'row-a',
  type: 'discussion_mention',
  alsoListedAs: [],
  revision: 'rev',
  latestAt: 1,
  actor: undefined,
  actions: [],
  unseen: true,
  count: 2,
  content: {
    entity: { type: 'document', id: 'doc-a', name: 'Plan' } as never,
    notifications: [newest, older],
  },
  ...overrides,
});

const app = (overrides: Partial<InboxRowMenu> = {}): InboxRowMenu => ({
  canAppendSplit: () => true,
  isOpenInSplit: () => false,
  canOpenInNewTab: () => true,
  hasLink: () => true,
  copyLink: vi.fn(async () => true),
  markEmailRead: vi.fn(async () => {}),
  notificationItems: () => [
    { id: 'mute', label: 'Mute', onClick: () => {} },
    { id: 'notification-settings', label: 'Settings', onClick: () => {} },
  ],
  ...overrides,
});

const actions = (): InboxMenuActions => ({
  markDone: vi.fn(),
  markRead: vi.fn(),
  open: vi.fn(),
  restoreFocus: vi.fn(),
});

const ids = (groups: SoupEntityActionGroup[]) =>
  groups.map((group) => group.items.map((item) => item.id));

const item = (groups: SoupEntityActionGroup[], id: string) => {
  const found = groups.flatMap((group) => group.items).find((i) => i.id === id);
  if (!found) throw new Error(`no ${id} item`);
  return found;
};

const menu = (
  target: InboxMenuTarget,
  host: InboxRowMenu = app(),
  list: InboxMenuActions = actions(),
  beside = true
) => inboxMenuGroups(target, list, host, { beside });

describe('inboxMenuGroups', () => {
  it('lists an unread row’s choices in Home’s order', () => {
    expect(ids(menu({ row: row() }))).toEqual([
      ['mark-done', 'mark-read', 'open-in-split', 'open-in-tab'],
      ['copy-link'],
      ['mute', 'notification-settings'],
    ]);
  });

  it('offers Mark Read only while the row is unread', () => {
    expect(ids(menu({ row: row({ unseen: false }) }))[0]).toEqual([
      'mark-done',
      'open-in-split',
      'open-in-tab',
    ]);
  });

  it('gives a stack’s notification the same choices', () => {
    expect(ids(menu({ row: row(), notification: older }))).toEqual([
      ['mark-done', 'mark-read', 'open-in-split', 'open-in-tab'],
      ['copy-link'],
      ['mute', 'notification-settings'],
    ]);
  });

  it('opens nothing beside the list on touch', () => {
    expect(ids(menu({ row: row() }))[0]).toContain('open-in-split');
    expect(ids(menu({ row: row() }, app(), actions(), false))[0]).toEqual([
      'mark-done',
      'mark-read',
    ]);
  });

  it('leaves out a new split for an item a split already shows, and disables it without room', () => {
    expect(
      ids(menu({ row: row() }, app({ isOpenInSplit: () => true })))[0]
    ).not.toContain('open-in-split');
    const full = menu({ row: row() }, app({ canAppendSplit: () => false }));
    expect(item(full, 'open-in-split').disabled).toBe(true);
    expect(item(menu({ row: row() }), 'open-in-split').disabled).toBe(false);
  });

  it('offers a new tab only with desktop tabs', () => {
    expect(
      ids(menu({ row: row() }, app({ canOpenInNewTab: () => false })))[0]
    ).not.toContain('open-in-tab');
  });

  it('leaves out Copy Link and an empty group when there is nothing to link to', () => {
    expect(
      ids(
        menu(
          { row: row() },
          app({ hasLink: () => false, notificationItems: () => [] })
        )
      )
    ).toEqual([['mark-done', 'mark-read', 'open-in-split', 'open-in-tab']]);
  });

  it('marks the row done, or only the notification it was opened on', async () => {
    const list = actions();
    const target = { row: row() };
    await item(menu(target, app(), list), 'mark-done').onClick();
    expect(list.markDone).toHaveBeenLastCalledWith(target);

    const stacked = { row: row(), notification: older };
    await item(menu(stacked, app(), list), 'mark-done').onClick();
    expect(list.markDone).toHaveBeenLastCalledWith(stacked);
  });

  it('copies the row’s newest notification’s link, or the stacked one’s own', async () => {
    const host = app();
    await item(menu({ row: row() }, host), 'copy-link').onClick();
    expect(host.copyLink).toHaveBeenLastCalledWith(newest);

    await item(
      menu({ row: row(), notification: older }, host),
      'copy-link'
    ).onClick();
    expect(host.copyLink).toHaveBeenLastCalledWith(older);
  });

  it('marks an email row’s mail read along with the row', async () => {
    const host = app();
    const list = actions();
    const email = row({
      type: 'email',
      content: {
        entity: { type: 'email', id: 'thread-a', name: 'Numbers' } as never,
        notifications: [newest],
      },
    });
    await item(menu({ row: email }, host, list), 'mark-read').onClick();
    expect(list.markRead).toHaveBeenCalledWith(email);
    expect(host.markEmailRead).toHaveBeenCalledWith('thread-a');

    const other = app();
    await item(menu({ row: row() }, other, list), 'mark-read').onClick();
    expect(other.markEmailRead).not.toHaveBeenCalled();
  });

  it('opens beside the list in a new split or a new tab', async () => {
    const list = actions();
    const target = { row: row(), notification: older };
    const groups = menu(target, app(), list);
    await item(groups, 'open-in-split').onClick();
    expect(list.open).toHaveBeenLastCalledWith(target, { newSplit: true });
    await item(groups, 'open-in-tab').onClick();
    expect(list.open).toHaveBeenLastCalledWith(target, {
      newSplit: false,
      newTab: true,
    });
  });

  it('hands the notification items the list’s focus return', () => {
    const list = actions();
    const notificationItems = vi.fn(() => []);
    menu({ row: row() }, app({ notificationItems }), list);
    expect(notificationItems).toHaveBeenCalledWith(list.restoreFocus);
  });
});
