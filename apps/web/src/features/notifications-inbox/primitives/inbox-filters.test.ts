import { createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { ALL_INBOX_ROW_TYPES, INBOX_CATEGORIES } from '../core/inbox-filters';
import { createInboxFilters } from './inbox-filters';

const memoryStorage = () => {
  let saved: string | null = null;
  return {
    read: () => saved,
    write: (value: string) => {
      saved = value;
    },
  };
};

describe('createInboxFilters', () => {
  it('opens at the choice saved on the last visit', () => {
    createRoot((dispose) => {
      const storage = memoryStorage();
      expect(createInboxFilters(storage).filters().status).toBe('all');

      createInboxFilters(storage).setStatus('unread');
      expect(createInboxFilters(storage).filters().status).toBe('unread');

      createInboxFilters(storage).setStatus('all');
      expect(createInboxFilters(storage).filters().status).toBe('all');
      dispose();
    });
  });

  it('asks the feed for unread rows only under Unread', () => {
    createRoot((dispose) => {
      const filters = createInboxFilters(memoryStorage());
      expect(filters.scope().unreadOnly).toBe(false);

      filters.setStatus('unread');
      expect(filters.scope().unreadOnly).toBe(true);
      filters.toggleOnly('email');
      expect(filters.scope()).toEqual({
        rowTypes: filters.rowTypes(),
        allKinds: false,
        unreadOnly: true,
      });
      dispose();
    });
  });

  it('excludes a type, isolates it, and keeps None empty across visits', () => {
    createRoot((dispose) => {
      const storage = memoryStorage();
      const filters = createInboxFilters(storage);
      expect(filters.isSelected('email')).toBe(true);
      expect(filters.rowTypes()).toEqual(ALL_INBOX_ROW_TYPES);
      expect(filters.activeCount()).toBe(0);
      filters.setSelected('email', false);
      expect(filters.rowTypes()).not.toContain('email');
      expect(filters.activeCount()).toBe(1);
      filters.toggleOnly('email');
      expect(filters.isOnly('email')).toBe(true);
      expect(filters.rowTypes()).toEqual(['email', 'email_sharing_changed']);
      expect(createInboxFilters(storage).rowTypes()).toEqual(
        filters.rowTypes()
      );
      filters.setSelected('mentions', true);
      expect(filters.isOnly('email')).toBe(false);
      filters.selectNone();
      expect(filters.rowTypes()).toEqual([]);
      expect(filters.scope().allKinds).toBe(false);
      expect(createInboxFilters(storage).rowTypes()).toEqual([]);
      filters.setSelected('email', true);
      filters.setSelected('email', false);
      expect(filters.rowTypes()).toEqual([]);
      filters.toggleOnly('email');
      filters.toggleOnly('email');
      expect(filters.scope().allKinds).toBe(true);
      dispose();
    });
  });

  it('resets selected kinds without changing All or Unread', () => {
    createRoot((dispose) => {
      const storage = memoryStorage();
      const filters = createInboxFilters(storage);
      filters.setStatus('unread');
      filters.toggleOnly('email');
      expect(filters.isSelected('email')).toBe(true);

      filters.reset();
      expect(filters.isSelected('email')).toBe(true);
      expect(filters.scope()).toEqual({
        rowTypes: ALL_INBOX_ROW_TYPES,
        allKinds: true,
        unreadOnly: true,
      });
      expect(JSON.parse(storage.read()!)).toEqual({
        status: 'unread',
        categories: 'all',
      });
      dispose();
    });
  });

  it('distinguishes Select all from explicitly selecting every known kind', () => {
    createRoot((dispose) => {
      const filters = createInboxFilters(memoryStorage());
      expect(filters.scope().allKinds).toBe(true);
      // Enter adds an already checked row and closes the menu without narrowing All.
      filters.setSelected('email', true);
      expect(filters.scope().allKinds).toBe(true);
      filters.selectNone();
      for (const category of INBOX_CATEGORIES)
        filters.setSelected(category, true);
      expect(filters.rowTypes()).toEqual(ALL_INBOX_ROW_TYPES);
      expect(filters.scope().allKinds).toBe(false);
      expect(filters.hasTypeFilter()).toBe(true);
      filters.reset();
      expect(filters.hasTypeFilter()).toBe(false);
      expect(filters.scope().allKinds).toBe(true);
      dispose();
    });
  });

  it('writes converted filters immediately and reopens the new selection', () => {
    createRoot((dispose) => {
      const storage = memoryStorage();
      storage.write(
        JSON.stringify({ status: 'unread', hiddenCategories: ['email'] })
      );
      const filters = createInboxFilters(storage);
      expect(filters.isSelected('mentions')).toBe(true);
      expect(filters.activeCount()).toBe(1);
      expect(JSON.parse(storage.read()!)).toEqual({
        status: 'unread',
        categories: [
          'mentions',
          'replies',
          'messages',
          'comments',
          'tasks',
          'pull_requests',
          'calendar',
          'access',
          'agents',
          'team',
        ],
      });
      expect(createInboxFilters(storage).filters()).toEqual(filters.filters());
      filters.setSelected('email', true);
      expect(createInboxFilters(storage).isSelected('email')).toBe(true);
      dispose();
    });
  });
});
