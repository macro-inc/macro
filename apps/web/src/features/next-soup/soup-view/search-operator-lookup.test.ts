import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';

const channelsLoading = { value: false };
const items = [
  { bucket: 'channel', id: 'launch', data: { name: 'Launch' } },
  { bucket: 'channel', id: 'beta', data: { name: 'Launch "beta"' } },
  { bucket: 'dm', id: 'dm-ana', data: { name: 'Ana Lima' } },
];

vi.mock('@core/context/quickAccess', () => ({
  useQuickAccess: () => ({
    useList: (...buckets: string[]) => ({
      items: () => items.filter((item) => buckets.includes(item.bucket)),
      isLoading: () => channelsLoading.value,
    }),
  }),
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|viewer@example.com',
}));
vi.mock('@queries/email/mail-accounts', () => ({
  useMailAccountsQuery: () => ({ isPending: true }),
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

  it('says which kinds of name are still loading', () => {
    createRoot((dispose) => {
      channelsLoading.value = true;
      const lookup = createSearchOperatorLookup({
        options: () => [],
        defByOption: () => new Map(),
        loading: () => true,
      });
      expect(lookup().pending?.('tag')).toBe(true);
      expect(lookup().pending?.('channel')).toBe(true);
      expect(lookup().pending?.('inbox')).toBe(true);
      channelsLoading.value = false;
      dispose();
    });
  });
});
