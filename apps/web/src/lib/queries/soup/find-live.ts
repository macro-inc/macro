import type { ListFindHydration } from '@app/components/list/find/list-find-matches';
import {
  GroupSoupDocument,
  SoupDocument,
} from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlSoupCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import { graphqlSoupProjectionSupported } from '@service-storage/graphql-soup-transport';
import {
  type ReadSoupFindOptions,
  readSoupFindMatches,
  type SoupFindPorts,
} from './find';
import { graphqlSoupEntity } from './graphql/soup-entity';

/**
 * The find's own reads: the app's cache host, and network-only requests
 * under their own inputs, so a cached page never stands in for the server's
 * answer and no list shares them. Rows carry their notifications, as a
 * list's do, so the list's read filters judge them the same way.
 */
const LIVE_PORTS: SoupFindPorts = {
  cacheHost: () =>
    graphqlSoupProjectionSupported() ? getGraphqlSoupCacheHost() : undefined,
  fetchFlat: async (input, signal) => {
    const result = await getGraphqlSoupClient()
      .query(
        SoupDocument,
        { input },
        { requestPolicy: 'network-only', fetchOptions: { signal } }
      )
      .toPromise();
    if (result.error) throw result.error;
    const soup = result.data?.user.soup;
    if (!soup) throw new Error('Soup find page returned no data');
    return {
      items: soup.items,
      nextCursor: soup.nextCursor,
      stamps: soup.stamps,
    };
  },
  fetchGrouped: async (input, signal) => {
    const result = await getGraphqlSoupClient()
      .query(
        GroupSoupDocument,
        { input },
        { requestPolicy: 'network-only', fetchOptions: { signal } }
      )
      .toPromise();
    if (result.error) throw result.error;
    const bins = result.data?.user.groupSoup.bins;
    if (!bins) throw new Error('Soup find group page returned no data');
    return bins.map((bin) => ({
      key: bin.key,
      items: bin.items,
      nextCursor: bin.nextCursor,
    }));
  },
  entityOf: (record, { emailView, stamp }) =>
    graphqlSoupEntity(record, {
      emailView,
      stamps: stamp && {
        touchedAt: stamp.touchedAt,
        notifiedAt: stamp.notifiedAt,
      },
    }),
};

/** `readSoupFindMatches` over the app's cache and GraphQL client. */
export function readLiveSoupFindMatches(
  options: Omit<ReadSoupFindOptions, 'ports'>
): Promise<ListFindHydration | undefined> {
  return readSoupFindMatches({ ...options, ports: LIVE_PORTS });
}
