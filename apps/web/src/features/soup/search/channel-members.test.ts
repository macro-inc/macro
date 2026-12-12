import type { Accessor } from 'solid-js';
import { expect, it } from 'vitest';
import { searchMemberSources } from './channel-members';
import type { SoupSearchPoolEntry } from './context';

/** The provider's contract: the pool rereads the cache only while a hold
 * says it is searching. */
function fakeSearchContext(entries: SoupSearchPoolEntry[]) {
  const holds: Accessor<boolean>[] = [];
  return {
    entityPool: (searching: Accessor<boolean>) => {
      holds.push(searching);
      return () => entries;
    },
    readsCache: () => holds.some((searching) => searching()),
  };
}

it('reads the search pool without making it reread the cache', () => {
  const entries: SoupSearchPoolEntry[] = [];
  const search = fakeSearchContext(entries);

  const members = searchMemberSources(search, () => 'owner');

  expect(members.localPool?.()).toBe(entries);
  expect(search.readsCache()).toBe(false);
});
