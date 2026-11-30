import { mutationTraceParentOf } from '@app/lib/urql-solid/trace-parent-exchange';
import {
  createMutationQueueRunner,
  type MutationQueueRunner,
  queueAttemptOf,
} from '@graphql-cache/exchange/mutation-queue-runner';
import { networkRevalidationExchange } from '@graphql-cache/exchange/network-revalidation-exchange';
import {
  optimisticContextOf,
  withOptimisticMutationDisposition,
} from '@graphql-cache/exchange/optimistic';
import type { CacheHost } from '@graphql-cache/host/types';
import {
  type ClaimedMutation,
  INITIAL_CACHE_REVISION,
} from '@graphql-cache/protocol';
import {
  registerActiveGraphqlSoupQuery,
  registerGraphqlSoupRevalidations,
} from '@queries/soup/graphql/active-queries';
import { UpdateSoupEntityPropertyOptionsDocument } from '@service-storage/graphql/generated/graphql';
import {
  CombinedError,
  createClient,
  createRequest,
  type Exchange,
  gql,
  makeOperation,
  type Operation,
  type OperationResult,
  stringifyDocument,
} from '@urql/core';
import { expect, it, onTestFinished, vi } from 'vitest';
import { filter, makeSubject, map, mergeMap, pipe } from 'wonka';
import { saveCreatedEntityTags } from './created-entity-tags';

const mocks = vi.hoisted(() => ({
  client: vi.fn(),
  host: vi.fn(),
  invalidateLegacy: vi.fn(),
}));

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: mocks.client,
  getGraphqlCacheHost: mocks.host,
}));
vi.mock('@queries/soup/cache', () => ({
  invalidateSoupEntity: mocks.invalidateLegacy,
}));

const list = gql`query TagList($input: SoupInput!) {
  user { soup(input: $input) { items { displayName } } }
}`;
const input = {
  entityType: 'PROJECT',
  entityId: 'folder',
  properties: [
    {
      propertyDefinitionId: 'tags',
      addOptionIds: ['selected'],
      removeOptionIds: [],
    },
  ],
} satisfies Parameters<typeof saveCreatedEntityTags>[0];

it('queues maintained and unmaintained lists for a notification-free reply', async () => {
  const cached = { input: { initial: { limit: 3 } } };
  const uncached = { input: { initial: { limit: 4 } } };
  const committedQuery = vi.fn();
  const transport: Exchange = () => (ops) =>
    pipe(
      ops,
      map((operation) => {
        expect(mutationTraceParentOf(operation)).toBeDefined();
        const context = optimisticContextOf(operation);
        committedQuery(
          context?.revalidations.map(({ variablesJson }) =>
            JSON.parse(variablesJson)
          )
        );
        return withOptimisticMutationDisposition(
          { operation, data: {}, stale: false, hasNext: false },
          { kind: 'queued', transactionId: '42' }
        );
      })
    );
  const client = createClient({
    url: 'http://localhost/graphql',
    exchanges: [transport],
  });
  mocks.client.mockReturnValue(client);
  mocks.host.mockReturnValue({});
  onTestFinished(
    registerGraphqlSoupRevalidations(
      () => [{ document: list, variables: cached }],
      () => client,
      () => true
    )
  );
  onTestFinished(
    registerGraphqlSoupRevalidations(
      () => [{ document: list, variables: uncached }],
      () => client,
      () => false
    )
  );

  await saveCreatedEntityTags(input);

  expect(committedQuery).toHaveBeenCalledExactlyOnceWith([cached, uncached]);
  expect(mocks.invalidateLegacy).not.toHaveBeenCalled();
});

it.each([false, true])(
  'lets the no-cache exchange read a mounted list once (missing effect: %s)',
  async (missingEffect) => {
    let reads = 0;
    const seen: string[] = [];
    const exchange: Exchange = () => (ops) =>
      pipe(
        ops,
        filter((operation) => ['query', 'mutation'].includes(operation.kind)),
        map((operation) => {
          const data =
            operation.kind === 'mutation'
              ? {
                  updateSoupEntityPropertyOptions: {
                    effect: missingEffect
                      ? null
                      : {
                          __typename: 'SoupUpdated',
                          item: {
                            __typename: 'GraphqlSoupProject',
                            id: 'folder',
                          },
                        },
                  },
                }
              : {
                  user: {
                    soup: {
                      items:
                        ++reads === 1 ? [] : [{ displayName: 'Tagged folder' }],
                    },
                  },
                };
          const error =
            missingEffect && operation.kind === 'mutation'
              ? new CombinedError({
                  graphQLErrors: [
                    {
                      message: 'Committed entity is unavailable',
                      path: ['updateSoupEntityPropertyOptions', 'effect'],
                    },
                  ],
                })
              : undefined;
          return { operation, data, error, stale: false, hasNext: false };
        })
      );
    const client = createClient({
      url: 'http://localhost/graphql',
      exchanges: [networkRevalidationExchange(), exchange],
    });
    mocks.client.mockReturnValue(client);
    mocks.host.mockReturnValue(undefined);
    const refresh = vi.fn(async () => {});
    onTestFinished(
      registerActiveGraphqlSoupQuery({ isEnabled: () => true, refresh })
    );
    const subscription = client
      .query(list, { input: { initial: { limit: 8 } } })
      .subscribe(({ data }) => {
        const name = data?.user?.soup?.items?.[0]?.displayName;
        if (name) seen.push(name);
      });
    onTestFinished(() => subscription.unsubscribe());

    await saveCreatedEntityTags(input);

    expect(seen).toEqual(['Tagged folder']);
    expect(reads).toBe(2);
    expect(refresh).not.toHaveBeenCalled();
  }
);

it.each(['replay', 'live'] as const)(
  'recovers mounted lists after the composer write commits without its row (%s)',
  async (mode) => {
    vi.useFakeTimers();
    onTestFinished(() => {
      vi.useRealTimers();
    });
    const operation = makeOperation(
      'mutation',
      createRequest(UpdateSoupEntityPropertyOptionsDocument, { input }),
      { url: 'http://localhost/graphql', requestPolicy: 'cache-first' }
    );
    const claim: ClaimedMutation = {
      transactionId: '1',
      uuid: crypto.randomUUID(),
      query: stringifyDocument(operation.query),
      operationName: 'UpdateSoupEntityPropertyOptions',
      variables: operation.variables,
      leaseGeneration: '1',
      attemptCount: 1,
      serverFailureCount: 0,
      superseded: false,
      requiresConfirmation: false,
    };
    const commit = vi.fn<CacheHost['commitOptimisticWrite']>(async () => ({
      kind: 'committed',
      revision: INITIAL_CACHE_REVISION,
      revisionAdvanced: true,
      changed: [],
      affectedOps: [],
      reset: false,
    }));
    const rollback = vi.fn<CacheHost['rollbackOptimisticWrite']>(async () => ({
      kind: 'rolled-back',
      revision: INITIAL_CACHE_REVISION,
      revisionAdvanced: true,
      changed: [],
      affectedOps: [],
      reset: false,
    }));
    const host = {
      commitOptimisticWrite: commit,
      rollbackOptimisticWrite: rollback,
      currentRevision: async () => INITIAL_CACHE_REVISION,
      claimNextMutation: vi.fn().mockResolvedValueOnce(claim),
    } as unknown as CacheHost;
    const forwarded: Operation[] = [];
    const revalidate = vi.fn(async () => {});
    let runner: MutationQueueRunner;
    runner = createMutationQueueRunner({
      host,
      client: createClient({
        url: 'http://localhost/graphql',
        exchanges: [
          () => (operations) =>
            pipe(
              operations,
              filter((op) => op.kind === 'mutation'),
              mergeMap((op) => {
                forwarded.push(op);
                return makeSubject<OperationResult>().source;
              })
            ),
        ],
      }),
      options: {},
      owner: {
        claimOwner: () => 'owner',
        holds: () => true,
        departed: () => undefined,
        dispose: () => {},
      },
      forward: (op) => forwarded.push(op),
      writeThrough: (result) =>
        runner.settle(result, queueAttemptOf(result.operation)!),
      cacheDocument: (op) => ({
        query: stringifyDocument(op.query),
        operationName: claim.operationName,
        variables: op.variables ?? {},
      }),
      deleteReportedRecords: async () => ({ attempted: false }),
      replayExplicitEffects: () => undefined,
      revalidate,
    });
    onTestFinished(() => runner.dispose());
    if (mode === 'replay') {
      runner.start();
      await vi.advanceTimersByTimeAsync(0);
    } else {
      await runner.admit(
        operation,
        {
          transactionId: claim.transactionId,
          revision: INITIAL_CACHE_REVISION,
          revisionAdvanced: true,
          changed: [],
          affectedOps: [],
          reset: false,
          upsertKind: { kind: 'inserted' },
          initialClaim: { kind: 'claimed', mutation: claim },
        },
        runner.epoch()
      );
    }

    expect(forwarded).toHaveLength(1);
    const sent = forwarded[0]!;
    const settled = await runner.settle(
      {
        operation: sent,
        data: { updateSoupEntityPropertyOptions: { effect: null } },
        error: new CombinedError({
          graphQLErrors: [
            {
              message: 'Committed entity is unavailable',
              path:
                mode === 'live'
                  ? [
                      'updateSoupEntityPropertyOptions',
                      'effect',
                      'item',
                      'properties',
                    ]
                  : ['updateSoupEntityPropertyOptions', 'effect'],
            },
          ],
        }),
        stale: false,
        hasNext: false,
      },
      queueAttemptOf(sent)!
    );
    expect(settled.error).toBeUndefined();
    expect(commit).toHaveBeenCalledOnce();
    expect(rollback).not.toHaveBeenCalled();
    expect(revalidate).toHaveBeenCalledExactlyOnceWith(
      [],
      expect.anything(),
      [],
      true
    );
  }
);
