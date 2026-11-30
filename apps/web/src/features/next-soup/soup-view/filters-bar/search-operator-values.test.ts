import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';

type ListOptions = {
  buckets: string[];
  searchTerm: () => string;
  peopleMode: string;
  enabled: () => boolean;
};

const lists: ListOptions[] = [];

vi.mock('@core/context/quickAccess', () => ({
  useQuickAccess: () => ({
    useList: (...args: (string | ListOptions)[]) => {
      const [first] = args;
      if (typeof first === 'object') {
        lists.push(first);
        return {
          items: () =>
            first.enabled()
              ? [
                  {
                    id: 'teammate',
                    bucket: 'person',
                    data: { email: 'Pat@Example.com', name: 'Pat Lee' },
                  },
                  {
                    id: 'stranger',
                    bucket: 'person',
                    data: { email: 'pat@example.org', name: null },
                  },
                ]
              : [],
        };
      }
      return {
        items: () =>
          [
            { bucket: 'channel', data: { name: 'Launch' } },
            { bucket: 'dm', data: { name: 'Ana Lima' } },
          ].filter((item) => args.includes(item.bucket)),
      };
    },
  }),
}));
vi.mock('@queries/email/mail-accounts', () => ({
  useMailAccountsQuery: () => ({}),
}));
vi.mock('@queries/gate', () => ({ queryReadyGate: () => false }));
vi.mock('./tag-filter-state', () => ({
  createTagOptions: () => ({ options: () => [] }),
}));

const { createSearchOperatorValues } = await import('./search-operator-values');

describe('createSearchOperatorValues', () => {
  it('offers DMs by the names they show, beside channels', () => {
    createRoot((dispose) => {
      const values = createSearchOperatorValues(() => undefined);
      expect(values().channels).toEqual(['Launch', 'Ana Lima']);
      dispose();
    });
  });

  it('offers people as @ mentions rank them, only while one is typed', () => {
    createRoot((dispose) => {
      let typed: string | undefined;
      const values = createSearchOperatorValues(() => typed);
      expect(values().people).toEqual([]);

      typed = 'pat';
      const people = createSearchOperatorValues(() => typed);
      expect(people().people).toEqual([
        { id: 'teammate', email: 'pat@example.com', name: 'Pat Lee' },
        { id: 'stranger', email: 'pat@example.org', name: undefined },
      ]);
      const list = lists.at(-1);
      expect(list?.peopleMode).toBe('mention');
      expect(list?.buckets).toEqual(['person']);
      expect(list?.searchTerm()).toBe('pat');
      dispose();
    });
  });
});
