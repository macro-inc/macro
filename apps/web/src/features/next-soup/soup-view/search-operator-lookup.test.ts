import { onlineManager } from '@tanstack/solid-query';
import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';

const state = vi.hoisted(() => ({
  directoryComplete: true,
  directoryFailed: false,
  inboxesPending: false,
}));
const items = [
  { bucket: 'channel', id: 'launch', data: { name: 'Launch' } },
  { bucket: 'channel', id: 'beta', data: { name: 'Launch "beta"' } },
  { bucket: 'dm', id: 'dm-ana', data: { name: 'Ana Lima' } },
];

vi.mock('@core/context/quickAccess', () => ({
  useQuickAccess: () => ({
    useList: (...buckets: string[]) => ({
      items: () => items.filter((item) => buckets.includes(item.bucket)),
    }),
  }),
}));
vi.mock('@core/context/channels', () => ({
  useChannelDirectory: () => ({
    complete: () => state.directoryComplete,
    failed: () => state.directoryFailed,
  }),
}));
vi.mock('@queries/contacts/named-people', () => ({
  // The search text's people's names, each answered as the directory would.
  useNamedPeople:
    (_: unknown, names: () => readonly string[]) => (name: string) =>
      names().includes(name)
        ? name === 'pine'
          ? ['macro|pine@example.com']
          : name === 'slow'
            ? undefined
            : []
        : [],
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|viewer@example.com',
}));
vi.mock('@queries/email/mail-accounts', () => ({
  useMailAccountsQuery: () => ({
    get isPending() {
      return state.inboxesPending;
    },
  }),
}));
vi.mock('@queries/gate', () => ({ queryReadyGate: () => false }));

const { createSearchOperatorLookup } = await import('./search-operator-lookup');

describe('createSearchOperatorLookup', () => {
  it('reaches a DM by the name the channel list shows for it', () => {
    createRoot((dispose) => {
      const lookup = createSearchOperatorLookup({
        options: () => [],
        defByOption: () => new Map(),
        loading: () => false,
      });
      expect(lookup().channels('ana lima')).toEqual(['dm-ana']);
      expect(lookup().channels('Launch')).toEqual(['launch']);
      expect(lookup().channels('launch beta')).toEqual(['beta']);
      dispose();
    });
  });

  it('reaches a tag by its name as typed, quotes left out', () => {
    createRoot((dispose) => {
      const lookup = createSearchOperatorLookup({
        options: () => [
          { id: 'plan', label: 'Q3 "Plan"' },
          { id: 'fire', label: '🔥' },
        ],
        defByOption: () =>
          new Map([
            ['plan', 'tags-1'],
            ['fire', 'tags-1'],
          ]),
        loading: () => false,
      });
      expect(lookup().tags('q3 plan')).toEqual([
        { propertyId: 'tags-1', optionId: 'plan' },
      ]);
      expect(lookup().tags('🔥')).toEqual([
        { propertyId: 'tags-1', optionId: 'fire' },
      ]);
      dispose();
    });
  });

  it('says which kinds of name are still loading, each by its own source', () => {
    const pending = (tagsLoading: boolean) =>
      createRoot((dispose) => {
        const lookup = createSearchOperatorLookup({
          options: () => [],
          defByOption: () => new Map(),
          loading: () => tagsLoading,
        });
        const kinds = (['tag', 'channel', 'inbox'] as const).filter(
          (kind) => lookup().pending?.(kind) === true
        );
        dispose();
        return kinds;
      });
    try {
      expect(pending(false)).toEqual([]);
      expect(pending(true)).toEqual(['tag']);
      state.directoryComplete = false;
      expect(pending(false), 'the directory still paging').toEqual(['channel']);
      state.directoryFailed = true;
      expect(pending(false), 'a failed read waits no longer').toEqual([]);
      state.directoryFailed = false;
      state.inboxesPending = true;
      expect(pending(false)).toEqual(['channel', 'inbox']);
      onlineManager.setOnline(false);
      expect(pending(true), 'offline, nothing more will load').toEqual([]);
    } finally {
      onlineManager.setOnline(true);
      state.directoryComplete = true;
      state.directoryFailed = false;
      state.inboxesPending = false;
    }
  });

  it('resolves the people the search text names, by name', () => {
    createRoot((dispose) => {
      const lookup = createSearchOperatorLookup(
        {
          options: () => [],
          defByOption: () => new Map(),
          loading: () => false,
        },
        () => 'assignee:Pine OR assignee:slow from:nobody budget'
      );
      expect(lookup().people?.('pine')).toEqual(['macro|pine@example.com']);
      expect(lookup().people?.('slow'), 'still answering').toBeUndefined();
      expect(lookup().people?.('nobody')).toEqual([]);
      expect(lookup().people?.('other'), 'not in the text').toEqual([]);
      dispose();
    });
  });
});
