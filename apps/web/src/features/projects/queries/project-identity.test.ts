import { revalidateActivityQueries } from '@queries/activity/push-registry';
import { createClient, type Exchange } from '@urql/core';
import { createRoot } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { fromValue, mergeMap, pipe } from 'wonka';

const soup = vi.hoisted(() => ({
  host: undefined as { disabled: boolean } | undefined,
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupCacheHost: () => soup.host,
  getGraphqlSoupClient: () => {
    throw new Error('The test must inject a client');
  },
}));
vi.mock('@app/features/entity-appearance/queries/pending-appearance', () => ({
  usePendingEntityAppearance: () => () => undefined,
}));

import { createProjectIdentityQuery } from './project-identity';

const PROJECT = 'project-a';

function identity(id: string) {
  return {
    __typename: 'GraphqlSoupInitiative' as const,
    id,
    appearance: null,
    displayName: 'Launch',
    metadata: { ownerId: 'owner' },
    viewerPermission: {
      __typename: 'GraphqlAccessLevelPermission' as const,
      accessLevel: 'EDIT' as const,
    },
  };
}

/** A client whose server answers every identity read and counts them. */
function serverClient() {
  const reads: string[] = [];
  const exchange: Exchange = () => (operations) =>
    pipe(
      operations,
      mergeMap((operation) => {
        if (operation.kind === 'query') {
          reads.push(
            String(
              (operation.variables as { initiativeId: string }).initiativeId
            )
          );
        }
        return fromValue({
          operation,
          data: {
            user: {
              __typename: 'GraphqlUser',
              id: 'viewer',
              visibleInitiative: identity(
                String(
                  (operation.variables as { initiativeId: string }).initiativeId
                )
              ),
            },
          },
          stale: false,
          hasNext: false,
        });
      })
    );
  const client = createClient({
    url: 'http://test.invalid/graphql',
    exchanges: [exchange],
  });
  return { client, reads };
}

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  soup.host = undefined;
});

const settle = () => new Promise((resolve) => setTimeout(resolve, 20));

function mountIdentity(client: ReturnType<typeof serverClient>['client']) {
  return createRoot((cleanup) => {
    dispose = cleanup;
    return createProjectIdentityQuery(
      () => client,
      () => 'viewer',
      () => PROJECT
    );
  });
}

it('reads a chip once and never again for activity while the cache keeps it', async () => {
  soup.host = { disabled: false };
  const { client, reads } = serverClient();
  mountIdentity(client);
  await vi.waitFor(() => expect(reads).toEqual([PROJECT]));

  await revalidateActivityQueries(client, new Set(['channel', 'document']));
  await revalidateActivityQueries(client, new Set([PROJECT]));
  await revalidateActivityQueries(client, null);
  await settle();
  expect(reads).toEqual([PROJECT]);
});

it('without the cache, reads a chip again only for activity naming its project', async () => {
  const { client, reads } = serverClient();
  mountIdentity(client);
  await vi.waitFor(() => expect(reads).toEqual([PROJECT]));

  await revalidateActivityQueries(client, new Set(['channel', 'other']));
  await settle();
  expect(reads).toEqual([PROJECT]);

  await revalidateActivityQueries(client, new Set([PROJECT]));
  await vi.waitFor(() => expect(reads).toEqual([PROJECT, PROJECT]));

  // A disabled host applies no patches either.
  soup.host = { disabled: true };
  await revalidateActivityQueries(client, null);
  await vi.waitFor(() => expect(reads).toHaveLength(3));
});
