import fc from 'fast-check';
import { expect, it, vi } from 'vitest';
import { soupItemRecordArbitraries } from './graphql/soup-record-arbitrary';

const soup = vi.hoisted(() => ({ fetchPage: vi.fn() }));

vi.mock('./graphql/fetch-page', () => ({
  fetchGraphqlSoupPage: soup.fetchPage,
}));
vi.mock('../client', () => ({ queryClient: {} }));
vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: (block: unknown) => `default ${String(block)}`,
  itemToSafeName: (item: { name?: string }) => item.name,
}));
vi.mock('@core/context/channels', () => ({ useChannelDirectory: vi.fn() }));
vi.mock('@core/user', () => ({ emailToId: vi.fn() }));

import { fetchRecentlyViewed } from './recently-viewed';

it('dates a channel never viewed by when it was last interacted with', async () => {
  const channels =
    soupItemRecordArbitraries('SoupPreviewPage').get('GraphqlSoupChannel');
  if (!channels) throw new Error('the recently viewed page selects channels');
  const INTERACTED = '2026-11-20T10:00:00Z';
  await fc.assert(
    fc.asyncProperty(channels, async (generated) => {
      const record = {
        ...generated,
        viewedAt: null,
        interactedAt: INTERACTED,
      };
      soup.fetchPage.mockResolvedValueOnce({
        items: [record],
        nextCursor: null,
      });
      const [item] = await fetchRecentlyViewed();
      expect(item).toEqual({ id: generated.id, viewedAt: INTERACTED });
    }),
    { numRuns: 50, seed: 12_406 }
  );
});
