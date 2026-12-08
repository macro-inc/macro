import { expect, it } from 'vitest';
import {
  blockedInbox,
  type EmptyStateLink,
  emptyStateKind,
  syncingInbox,
} from './empty-state';

const everywhere = () => true;
const inbox = (change: Partial<EmptyStateLink> = {}): EmptyStateLink => ({
  id: 'selected',
  is_sync_active: true,
  needs_reauth: false,
  sync_status: 'UP_TO_DATE',
  ...change,
});
const shown = {
  emailActive: true,
  noInboxesSelected: false,
  unsearchedFolder: false,
  search: false,
  filtersChanged: false,
  blocked: false,
  syncing: false,
};

it('keeps an active search or filter actionable while an inbox syncs or needs attention', () => {
  expect(
    emptyStateKind({ ...shown, search: true, syncing: true, blocked: true })
  ).toBe('search');
  expect(
    emptyStateKind({ ...shown, filtersChanged: true, blocked: true })
  ).toBe('filters');
});

it('shows mailbox health before first-sync progress, and both before the tab', () => {
  expect(emptyStateKind({ ...shown, blocked: true, syncing: true })).toBe(
    'blocked'
  );
  expect(emptyStateKind({ ...shown, syncing: true })).toBe('syncing');
  expect(emptyStateKind(shown)).toBe('tab');
});

it('counts only inboxes in view', () => {
  const links = [
    inbox({ id: 'other', sync_status: 'SYNCING' }),
    inbox({ id: 'broken', mailbox_issue: 'unknown' }),
  ];
  const onlySelected = (id: string) => id === 'selected';

  expect(syncingInbox(links, onlySelected)).toBe(false);
  expect(blockedInbox(links, onlySelected)).toBeUndefined();
  expect(syncingInbox(links, everywhere)).toBe(true);
  expect(blockedInbox(links, everywhere)?.link.id).toBe('broken');
});

it('keeps an unreadable saved password as mailbox health even while sign-in is needed', () => {
  expect(
    blockedInbox(
      [
        inbox({
          needs_reauth: true,
          sync_status: 'ERROR',
          mailbox_issue: 'credentials_unreadable',
        }),
      ],
      everywhere
    )?.issue
  ).toBe('credentials_unreadable');
  expect(
    blockedInbox(
      [inbox({ needs_reauth: true, mailbox_issue: 'unknown' })],
      everywhere
    )
  ).toBeUndefined();
});
