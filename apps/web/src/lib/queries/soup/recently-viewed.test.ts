import { beforeEach, expect, it, vi } from 'vitest';

const soup = vi.hoisted(() => ({
  fetchPage: vi.fn(),
  entities: new Map<string, unknown>(),
}));

vi.mock('./graphql/fetch-page', () => ({
  fetchGraphqlSoupPage: soup.fetchPage,
}));
vi.mock('./graphql/soup-entity', () => ({
  graphqlSoupEntity: (record: { id: string }) => soup.entities.get(record.id),
}));
vi.mock('../client', () => ({ queryClient: {} }));

import {
  firstPageRecord,
  recordedFirstPage,
} from './graphql/first-page-golden';
import { fetchRecentlyViewed, RECENTLY_VIEWED_INPUT } from './recently-viewed';

beforeEach(() => {
  soup.fetchPage.mockReset();
  soup.entities.clear();
});

it('reads the viewed time of each entity that can be viewed', async () => {
  const VIEWED = '2026-11-20T10:00:00Z';
  soup.entities.set('doc', { type: 'document', id: 'doc', viewedAt: VIEWED });
  soup.entities.set('chan', { type: 'channel', id: 'chan', viewedAt: VIEWED });
  soup.entities.set('unseen', { type: 'chat', id: 'unseen' });
  // Never viewed, only joined or fired.
  for (const type of [
    'call',
    'foreign',
    'channel_thread',
    'calendar_event',
    'harness',
    'team',
  ])
    soup.entities.set(type, { type, id: type, viewedAt: VIEWED });
  // `hidden` has no entity: no view may show it.
  const ids = ['doc', 'chan', 'unseen', 'call', 'team', 'hidden'];
  soup.fetchPage.mockResolvedValue({
    items: ids.map((id) => ({ __typename: 'GraphqlSoupDocument', id })),
    nextCursor: null,
  });

  await expect(fetchRecentlyViewed()).resolves.toEqual([
    { id: 'doc', viewedAt: VIEWED },
    { id: 'chan', viewedAt: VIEWED },
    { id: 'unseen', viewedAt: undefined },
  ]);
  expect(soup.fetchPage).toHaveBeenCalledWith(RECENTLY_VIEWED_INPUT, {
    requestPolicy: 'network-only',
  });
});

it('sends the first page and input key recently viewed sent before', () => {
  expect(firstPageRecord(RECENTLY_VIEWED_INPUT.initial)).toEqual(
    recordedFirstPage('recently-viewed')
  );
});
