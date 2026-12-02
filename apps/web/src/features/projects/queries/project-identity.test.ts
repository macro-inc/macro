import { revalidateActivityQueries } from '@queries/activity/push-registry';
import {
  refreshInitiativeReaders,
  revalidateInitiativeListsForSoupUpdates,
} from '@queries/soup/graphql/initiative-list-revalidation';
import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import { createClient, type Exchange } from '@urql/core';
import { createRoot } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { fromPromise, fromValue, mergeMap, pipe } from 'wonka';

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
function serverClient(visible: () => boolean = () => true) {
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
              visibleInitiative: visible()
                ? identity(
                    String(
                      (operation.variables as { initiativeId: string })
                        .initiativeId
                    )
                  )
                : null,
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

const initiativePatch = (id: string) =>
  ({
    __typename: 'SoupUpdated',
    item: { __typename: 'GraphqlSoupInitiative', id },
  }) as SoupUpdatesSubscription['soupUpdates'][number];

it('with the cache, reads a missing project again once a patch shares it', async () => {
  soup.host = { disabled: false };
  let shared = false;
  const { client, reads } = serverClient(() => shared);
  const chip = mountIdentity(client);
  await vi.waitFor(() => expect(chip.isSuccess).toBe(true));
  expect(chip.data).toBeUndefined();
  const before = reads.length;

  // A patch about another project changes nothing for this chip.
  await revalidateInitiativeListsForSoupUpdates([initiativePatch('other')]);
  await settle();
  expect(reads).toHaveLength(before);

  shared = true;
  await revalidateInitiativeListsForSoupUpdates([initiativePatch(PROJECT)]);
  await vi.waitFor(() => expect(chip.data).toBeDefined());
  expect(reads).toHaveLength(before + 1);
});

it('reads a project again that the viewer gained while its first read was out', async () => {
  soup.host = { disabled: false };
  let shared = false;
  const reads: Array<() => void> = [];
  // Each read answers as the server saw it when the read arrived.
  const exchange: Exchange = () => (operations) =>
    pipe(
      operations,
      mergeMap((operation) => {
        const visible = shared;
        return fromPromise(
          new Promise((resolve) => {
            reads.push(() =>
              resolve({
                operation,
                data: {
                  user: {
                    __typename: 'GraphqlUser',
                    id: 'viewer',
                    visibleInitiative: visible ? identity(PROJECT) : null,
                  },
                },
                stale: false,
                hasNext: false,
              })
            );
          })
        );
      })
    );
  const client = createClient({
    url: 'http://test.invalid/graphql',
    exchanges: [exchange],
  });
  const chip = mountIdentity(client);
  await vi.waitFor(() => expect(reads).toHaveLength(1));

  // Access granted while the first read is out: no Soup patch follows.
  shared = true;
  const told = refreshInitiativeReaders({
    updated: new Set([PROJECT]),
    deleted: false,
    taskProjects: new Set(),
  });
  // The read from before the grant answers that the project is missing.
  reads.shift()?.();
  await vi.waitFor(() => expect(reads.length).toBeGreaterThan(0));
  for (const answer of reads.splice(0)) answer();
  await told;
  await vi.waitFor(() => expect(chip.data).toBeDefined());
});

it('with the cache, reads a shown project nothing for its patch', async () => {
  soup.host = { disabled: false };
  const { client, reads } = serverClient();
  const chip = mountIdentity(client);
  await vi.waitFor(() => expect(chip.data).toBeDefined());

  await revalidateInitiativeListsForSoupUpdates([initiativePatch(PROJECT)]);
  await settle();
  expect(reads).toEqual([PROJECT]);
});
