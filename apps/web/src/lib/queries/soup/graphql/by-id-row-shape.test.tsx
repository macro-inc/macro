// A channel-list by-ID read whose rows change source while it is mounted:
// the cache answers, its owner changes and the read goes direct, then the new
// owner answers. Below the items projection the live query holds the cache's
// engine-shaped rows and a direct page's server records (by-id-switch.test.ts
// checks each); every consumer reads the projection, which shapes both alike.
import type { ChannelEntity } from '@entity';
import type { OperationResult } from '@urql/core';
import { createComputed, For } from 'solid-js';
import { render } from 'solid-js/web';
import { afterEach, expect, it, vi } from 'vitest';

const getGraphqlSoupClientMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupNetworkClientMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupCacheHostMock = vi.hoisted(() => vi.fn());
const readRecordsByKeysMock = vi.hoisted(() => vi.fn());
const mapGraphqlSoupItemMock = vi.hoisted(() => vi.fn((item) => item));
const makeGraphqlSoupInputMock = vi.hoisted(() => vi.fn());
// The keyed path's mapping, for rows that are not shaped channel-list rows.
const graphqlSoupEntityMock = vi.hoisted(() =>
  vi.fn((record: { __typename: string; id: string }) => ({
    type: 'unshaped',
    id: record.id,
    typename: record.__typename,
  }))
);

vi.mock('../../../graphql-cache/exchange/record-selection', () => ({
  selectRecords: vi.fn((document) => ({ document })),
  readRecordsByKeys: readRecordsByKeysMock,
}));

vi.mock('../../../graphql-cache/exchange/normalized-cache-exchange', () => ({
  normalizedCacheResultMetadata: (result: OperationResult) =>
    result.extensions?.__macroNormalizedCache,
}));

vi.mock('@service-storage/graphql-soup', () => ({
  emailThreadSortTs: (record: {
    latestInboundMessageTs?: string;
    updatedAt: string;
  }) => record.latestInboundMessageTs ?? record.updatedAt,
  getGraphqlSoupClient: getGraphqlSoupClientMock,
  getGraphqlSoupNetworkClient: getGraphqlSoupNetworkClientMock,
  getGraphqlSoupCacheHost: getGraphqlSoupCacheHostMock,
  hasGraphqlCacheHost: () => getGraphqlSoupCacheHostMock() !== undefined,
  graphqlSoupProjectionSupported: () => true,
  mapGraphqlSoupItem: mapGraphqlSoupItemMock,
}));

vi.mock('./soup-entity', () => ({
  graphqlSoupEntity: graphqlSoupEntityMock,
  graphqlSoupRecordDisplayable: () => true,
  graphqlSoupRecordListed: () => true,
}));

vi.mock('../transform-utils', () => ({
  mapApiSoupItemToEntity: vi.fn((item) => item),
}));

vi.mock('./ast', () => ({
  makeGraphqlSoupInput: makeGraphqlSoupInputMock,
}));

vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});

import { CACHE_READ_DEADLINE_MS } from '../../cache-read';
import {
  BY_ID_ENTITIES,
  cached,
  cacheKey,
  changeOwner,
  deferred,
  directKey,
  directOnly,
  graphqlSoupPage,
  holding,
  installByIdHost,
  REVISION_1,
} from './by-id-read.test-helpers';
import { createGraphqlSoupAstItemsQuery } from './items';

afterEach(() => {
  vi.useRealTimers();
});
it('renders every channel name while its rows move from the cache to a direct page and back', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
  makeGraphqlSoupInputMock.mockReturnValue({
    initial: { sortMethod: 'CREATED_AT', limit: 2 },
  });
  const replacement = deferred<void>();
  let owner = 'first';
  const fakes = installByIdHost(async () => {
    if (owner === 'first') return holding([cacheKey, directKey]);
    // The replacement owner answers only when the test lets it.
    await replacement.promise;
    return holding([cacheKey, directKey], REVISION_1);
  });
  // Every list a consumer sees, not only the settled ones: each channel's
  // name, or the type of an entity that is not a channel.
  const seen: string[][] = [];
  const container = document.createElement('div');
  const unmount = render(() => {
    const query = createGraphqlSoupAstItemsQuery(
      () => ({ params: {}, body: {} }),
      () => ({
        enabled: true,
        projection: 'channel-list',
        cacheFirstEntities: BY_ID_ENTITIES,
      })
    );
    const channels = () =>
      (query.data()?.entities ?? []).flatMap((entity) =>
        entity.type === 'channel' ? [entity as ChannelEntity] : []
      );
    createComputed(() =>
      seen.push(
        (query.data()?.entities ?? []).map((entity) =>
          entity.type === 'channel'
            ? (entity as ChannelEntity).name
            : `<${entity.type}>`
        )
      )
    );
    return (
      <ul>
        <For each={channels()}>{(channel) => <li>{channel.name}</li>}</For>
      </ul>
    );
  }, container);
  const rendered = () =>
    [...container.querySelectorAll('li')].map((item) => item.textContent);
  const fromCache = ['old cache', 'server name'];
  const fromDirectPage = ['direct read', 'direct read only'];
  try {
    // The cache answers.
    await vi.advanceTimersByTimeAsync(0);
    expect(fakes.network.executions).toHaveLength(0);
    expect(rendered()).toEqual(fromCache);

    // A new owner that has not answered by the deadline: the read goes
    // direct, and the server's records replace the cache's rows. Until then
    // the list is empty, as the generation fence drops the old owner's rows.
    owner = 'replacement';
    await changeOwner(fakes);
    await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
    expect(fakes.network.executions).toHaveLength(1);
    fakes.network.executions[0].nextFromNetwork(
      graphqlSoupPage({
        items: [
          { ...cached, channelName: 'direct read' },
          { ...directOnly, channelName: 'direct read only' },
        ],
        next_cursor: null,
      })
    );
    await vi.advanceTimersByTimeAsync(0);
    expect(rendered()).toEqual(fromDirectPage);

    // The new owner answers: its rows replace the direct page.
    replacement.resolve();
    await vi.advanceTimersByTimeAsync(0);
    expect(rendered()).toEqual(fromCache);

    // The list went cache -> direct page -> cache.
    const shown = seen.map((names) => names.join(','));
    const direct = shown.indexOf(fromDirectPage.join(','));
    expect(shown.indexOf(fromCache.join(','))).toBeLessThan(direct);
    expect(shown.lastIndexOf(fromCache.join(','))).toBeGreaterThan(direct);
    // No state, settled or not, shows a blank or fallback name, and no
    // channel took the keyed mapping: every source's row reached the
    // consumer as the same finished row.
    for (const names of seen) {
      for (const name of names) {
        expect(name).toMatch(/\S/);
        expect(name).not.toBe('Unknown Channel');
        expect(name).not.toMatch(/^</);
      }
    }
    expect(graphqlSoupEntityMock).not.toHaveBeenCalled();
  } finally {
    unmount();
  }
});
