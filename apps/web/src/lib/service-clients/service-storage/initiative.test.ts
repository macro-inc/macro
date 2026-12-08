import { withOptimisticMutationDisposition } from '@graphql-cache/exchange/optimistic';
import {
  CombinedError,
  createClient,
  type Exchange,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { describe, expect, it, vi } from 'vitest';
import { filter, map, pipe } from 'wonka';

vi.mock('./graphql-soup', () => ({
  getGraphqlSoupClient: () => {
    throw new Error('The test must inject a client');
  },
}));
vi.mock('../../queries/soup/graphql/record-fields', () => ({
  mapGraphqlProperties: () => [],
}));

import type { InitiativeDetailFieldsFragment } from './graphql/generated/graphql';
import { createInitiativeClient, initiativeUpdateInput } from './initiative';

const project = {
  __typename: 'GraphqlSoupInitiative',
  appearance: null,
  id: 'project-1',
  displayName: 'Launch',
  folderId: null,
  parentFolderId: null,
  metadata: {
    ownerId: 'macro|owner@example.com',
    updatedAt: '2026-09-22T12:00:00Z',
    createdAt: '2026-09-20T12:00:00Z',
  },
  viewerPermission: {
    __typename: 'GraphqlAccessLevelPermission',
    accessLevel: 'COMMENT',
  },
  memberIds: [],
  taskIds: ['task-1'],
  taskCount: 1,
  completedTaskCount: 0,
  properties: [],
  sharePermission: {
    __typename: 'InitiativeSharePermission',
    id: 'share-1',
    owner: 'macro|owner@example.com',
    linkShare: 'TEAM',
    linkShareAccessLevel: 'VIEW',
    teamShareAccessLevel: 'COMMENT',
    channelSharePermissions: [{ channelId: 'channel-1', accessLevel: 'EDIT' }],
  },
} satisfies InitiativeDetailFieldsFragment;

function clientWith(
  reply: (
    operation: Operation
  ) => Pick<OperationResult, 'data' | 'error' | 'extensions'>
) {
  const requests: Operation[] = [];
  const exchange: Exchange = () => (operations) =>
    pipe(
      operations,
      filter((operation) => operation.kind !== 'teardown'),
      map((operation) => {
        requests.push(operation);
        return { operation, stale: false, hasNext: false, ...reply(operation) };
      })
    );
  const graphql = createClient({
    url: 'https://example.test/graphql',
    exchanges: [exchange],
  });
  return {
    client: createInitiativeClient(
      () => graphql,
      () => graphql
    ),
    graphql,
    requests,
  };
}

describe('initiative GraphQL transport', () => {
  it('acknowledges a queued partial update without treating it as a full detail record', async () => {
    const { client } = clientWith((operation) =>
      withOptimisticMutationDisposition(
        {
          operation,
          data: {
            updateInitiative: {
              __typename: 'GraphqlSoupInitiative',
              id: 'project-1',
              displayName: 'Queued',
            },
          },
          stale: false,
          hasNext: false,
        },
        { kind: 'queued', transactionId: 'queued-update' }
      )
    );
    const result = await client.update('project-1', { name: 'Queued' });
    expect(result.isOk()).toBe(true);
    expect(result.isOk() && result.value).toBeUndefined();
  });

  it('reports a rejected edit instead of acknowledging it', async () => {
    const { client } = clientWith((operation) =>
      withOptimisticMutationDisposition(
        {
          operation,
          stale: false,
          hasNext: false,
          error: new CombinedError({
            graphQLErrors: [
              { message: 'Forbidden', extensions: { code: 'FORBIDDEN' } },
            ],
          }),
        },
        { kind: 'permanently-failed' }
      )
    );
    const result = await client.update('project-1', { name: 'Rejected' });
    expect(result.isErr() && result.error).toEqual([
      { code: 'FORBIDDEN', message: 'Forbidden' },
    ]);
  });
  it('preserves project identity and sharing levels on detail reads', async () => {
    const { client, requests } = clientWith(() => ({
      data: { user: { visibleInitiative: project } },
    }));
    const signal = new AbortController().signal;
    const result = await client.get('project-1', signal);
    expect(requests).toHaveLength(1);
    expect(requests[0].variables).toEqual({ initiativeId: 'project-1' });
    expect(requests[0].context.fetchOptions).toEqual({ signal });
    expect(requests[0].context.requestPolicy).toBe('network-only');
    expect(result.isOk() && result.value).toMatchObject({
      id: 'project-1',
      name: 'Launch',
      ownerId: 'macro|owner@example.com',
      updatedAt: '2026-09-22T12:00:00Z',
      createdAt: '2026-09-20T12:00:00Z',
      userAccessLevel: 'comment',
      taskIds: ['task-1'],
      sharePermission: {
        linkShare: 'TEAM',
        linkShareAccessLevel: 'view',
        teamShareAccessLevel: 'comment',
        channelSharePermissions: [
          { channel_id: 'channel-1', access_level: 'edit' },
        ],
      },
    });
  });

  it('reads a missing or hidden project as NOT_FOUND', async () => {
    const { client } = clientWith(() => ({
      data: { user: { visibleInitiative: null } },
    }));
    const result = await client.get('project-1');
    expect(result.isErr() && result.error).toEqual([
      { code: 'NOT_FOUND', message: 'initiative not found' },
    ]);
  });

  it('keeps detail controls read-only when no viewer permission is returned', async () => {
    const { client } = clientWith(() => ({
      data: {
        user: { visibleInitiative: { ...project, viewerPermission: null } },
      },
    }));
    const result = await client.get('project-1');
    expect(result.isOk() && result.value.userAccessLevel).toBe('view');
  });

  it('keeps omitted sharing fields distinct from explicit null when serializing a patch', () => {
    const patch = initiativeUpdateInput({
      sharePermission: {
        teamShareAccessLevel: null,
        channelSharePermissions: [
          { channelId: 'channel-1', operation: 'replace', accessLevel: 'edit' },
        ],
      },
    });
    expect(JSON.parse(JSON.stringify(patch))).toEqual({
      sharePermission: {
        teamShareAccessLevel: null,
        channelSharePermissions: [
          { channelId: 'channel-1', operation: 'REPLACE', accessLevel: 'EDIT' },
        ],
      },
    });
  });

  it('preserves authorization codes and rejects partial cached identity on access loss', async () => {
    const { client } = clientWith(() => ({
      data: { user: { visibleInitiative: project } },
      error: new CombinedError({
        graphQLErrors: [
          { message: 'Access revoked', extensions: { code: 'FORBIDDEN' } },
        ],
      }),
    }));
    const result = await client.get('project-1');
    expect(result.isErr() && result.error).toEqual([
      { code: 'FORBIDDEN', message: 'Access revoked' },
    ]);
  });

  it('rejects data that arrives after cancellation, even when the exchange returns it', async () => {
    const controller = new AbortController();
    const { client } = clientWith(() => {
      controller.abort();
      return { data: { user: { visibleInitiative: project } } };
    });
    const result = await client.get('project-1', controller.signal);
    expect(result.isErr()).toBe(true);
  });

  it('ensures the description surface without a write through the normalized cache', async () => {
    // A write through the cached client makes every project read in flight
    // stale, and the cache sends it again.
    const cached = clientWith(() => ({}));
    const network = clientWith(() => ({
      data: { ensureInitiativeDescriptionSurface: 'surface-1' },
    }));
    const client = createInitiativeClient(
      () => cached.graphql,
      () => network.graphql
    );

    const result = await client.ensureDescriptionSurface('project-1');

    expect(result.isOk() && result.value).toBe('surface-1');
    expect(cached.requests).toEqual([]);
    expect(
      network.requests.map((request) => [request.kind, request.variables])
    ).toEqual([['mutation', { initiativeId: 'project-1' }]]);
  });
});
