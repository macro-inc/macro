import { withOptimisticMutationDisposition } from '@graphql-cache/exchange/optimistic';
import { CombinedError } from '@urql/core';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  mutation: vi.fn(),
  refresh: vi.fn(),
  host: vi.fn(),
  unmaintained: vi.fn(),
  readAgain: vi.fn(),
  publishFolders: vi.fn(),
  refreshFolders: vi.fn(),
}));
vi.mock('@graphql-cache/exchange/network-revalidation-exchange', () => ({
  networkRevalidated: mocks.readAgain,
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getEntityGraphqlClient: () => ({ mutation: mocks.mutation }),
  getGraphqlCacheHost: mocks.host,
}));
vi.mock('../soup/graphql/active-queries', () => ({
  refreshActiveGraphqlSoupQueries: mocks.refresh,
  getUnmaintainedGraphqlSoupRevalidations: mocks.unmaintained,
}));
vi.mock('./graphql-folders', () => ({
  publishGraphqlFolderEffects: mocks.publishFolders,
  refreshActiveGraphqlFoldersQueries: mocks.refreshFolders,
}));
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});

import { UpdateEntitySharePoliciesDocument } from '@service-storage/graphql/generated/graphql';
import { authKeys } from '../auth/keys';
import { queryClient } from '../client';
import {
  createGraphqlSoupDeletion,
  soupOperationTime,
} from '../soup/graphql/optimistic-deletions';

const UNMAINTAINED = [{ document: 'unmaintained-list', variables: {} }];

import {
  duplicateEntities,
  duplicateEntity,
  moveEntities,
  moveEntity,
  restoreEntity,
  trashEntity,
  updateEntitySharePolicy,
  usesGraphqlSharePolicy,
} from './entity-mutations';

beforeEach(() => {
  vi.resetAllMocks();
  mocks.refresh.mockResolvedValue(undefined);
  mocks.refreshFolders.mockResolvedValue(undefined);
  mocks.host.mockReturnValue({ disabled: false });
  mocks.unmaintained.mockReturnValue(UNMAINTAINED);
  mocks.readAgain.mockReturnValue(false);
  mocks.mutation.mockReturnValue({
    toPromise: async () => ({
      data: {
        updateEntitySharePolicies: {
          results: [
            {
              __typename: 'GraphqlMutationSuccess',
              effects: [],
            },
          ],
        },
      },
    }),
  });
});

afterEach(() => queryClient.clear());

/** A move the cache queued, answered with its prediction. */
const queuedMove = () =>
  withOptimisticMutationDisposition(
    {
      operation: { context: {} },
      data: {
        moveEntities: {
          results: [{ __typename: 'GraphqlMutationSuccess', effects: [] }],
        },
      },
    } as never,
    { kind: 'queued', transactionId: 'move' }
  );

const trashed = (effects: unknown) => ({
  toPromise: async () => ({
    data: {
      trashEntities: {
        results: [
          { __typename: 'GraphqlMutationSuccess', effects: effects ?? [] },
        ],
      },
    },
    // Null: the trashed row could not be read back, so it is left out.
    error:
      effects === null
        ? new CombinedError({
            graphQLErrors: [
              {
                message: 'effects',
                path: ['trashEntities', 'results', 0, 'effects', 0, 'item'],
              },
            ],
          })
        : undefined,
  }),
});

it('reads only the lists the cache cannot keep current after a write', async () => {
  mocks.mutation.mockReturnValue(trashed([]));
  await trashEntity({ type: 'DOCUMENT', id: 'entity' });
  expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith({
    unmaintainedOnly: true,
  });
});

it('uses the accepted tombstone and reads only unmaintained lists', async () => {
  mocks.mutation.mockReturnValue({
    toPromise: async () => ({
      ...(await trashed([
        {
          __typename: 'GraphqlCacheDeletion',
          graphqlTypeName: 'GraphqlSoupDocument',
          entityId: 'entity',
        },
      ]).toPromise()),
      extensions: {
        __macroNormalizedCache: {
          source: 'live-network',
          cacheEffectsApplied: true,
        },
      },
    }),
  });
  const acknowledge = vi.fn<(ready: Promise<boolean>) => void>();
  await trashEntity(
    { type: 'DOCUMENT', id: 'entity' },
    { onAcknowledged: acknowledge, onDispatched: vi.fn() }
  );
  expect(acknowledge).toHaveBeenCalledOnce();
  await expect(acknowledge.mock.calls[0]?.[0]).resolves.toBe(true);
  expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith({
    unmaintainedOnly: true,
  });
});

it('uses the completed uncached exchange read as the deletion acknowledgement', async () => {
  mocks.host.mockReturnValue(undefined);
  mocks.readAgain.mockReturnValue(true);
  mocks.mutation.mockReturnValue(trashed([]));
  const acknowledge = vi.fn<(ready: Promise<boolean>) => void>();
  await trashEntity(
    { type: 'DOCUMENT', id: 'entity' },
    { onAcknowledged: acknowledge, onDispatched: vi.fn() }
  );
  expect(acknowledge).toHaveBeenCalledOnce();
  await expect(acknowledge.mock.calls[0]?.[0]).resolves.toBe(true);
  expect(mocks.refresh).not.toHaveBeenCalled();
});

it('keeps a deletion unacknowledged when both cache effects and recovery fail', async () => {
  mocks.mutation.mockReturnValue(trashed([]));
  mocks.refresh.mockRejectedValue(new Error('list read failed'));
  const acknowledge = vi.fn<(ready: Promise<boolean>) => void>();
  await trashEntity(
    { type: 'DOCUMENT', id: 'entity' },
    { onAcknowledged: acknowledge, onDispatched: vi.fn() }
  );
  expect(acknowledge).toHaveBeenCalledOnce();
  await expect(acknowledge.mock.calls[0]?.[0]).resolves.toBe(false);
  expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith({
    unmaintainedOnly: false,
    throwOnError: true,
  });
});

it('recovers a delete whose transport lost the server reply without retrying the write', async () => {
  const error = new CombinedError({
    networkError: new Error('connection lost'),
  });
  mocks.mutation.mockReturnValue({ toPromise: async () => ({ error }) });
  const acknowledge = vi.fn();
  await expect(
    trashEntity(
      { type: 'PROJECT', id: 'entity' },
      { onAcknowledged: acknowledge, onDispatched: vi.fn() }
    )
  ).rejects.toBe(error);
  expect(acknowledge).not.toHaveBeenCalled();
  expect(mocks.mutation).toHaveBeenCalledOnce();
  expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith({
    unmaintainedOnly: false,
  });
});

it('leaves recovery to the uncached exchange when a delete reply is lost', async () => {
  mocks.host.mockReturnValue(undefined);
  const error = new CombinedError({
    networkError: new Error('connection lost'),
  });
  mocks.mutation.mockReturnValue({ toPromise: async () => ({ error }) });
  await expect(
    trashEntity(
      { type: 'PROJECT', id: 'entity' },
      { onAcknowledged: vi.fn(), onDispatched: vi.fn() }
    )
  ).rejects.toBe(error);
  expect(mocks.refresh).not.toHaveBeenCalled();
});

it('leaves the lists to the client when its exchange read them all', async () => {
  // Without a live cache the exchange read every mounted list, each
  // successfully, before the write settled.
  mocks.host.mockReturnValue(undefined);
  mocks.readAgain.mockReturnValue(true);
  mocks.mutation.mockReturnValue(trashed([]));
  await trashEntity({ type: 'DOCUMENT', id: 'entity' });
  expect(mocks.refresh).not.toHaveBeenCalled();
});

it.each([
  ['a live cache', { disabled: false }],
  ['no live cache', undefined],
])(
  'reads every list after a write whose rows never came back, with %s',
  async (_, host) => {
    mocks.host.mockReturnValue(host);
    mocks.mutation.mockReturnValue(trashed(null));
    await trashEntity({ type: 'DOCUMENT', id: 'entity' });
    expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith({
      unmaintainedOnly: false,
    });
  }
);

it('queues a move with the lists to read once it commits, and reads none itself', async () => {
  mocks.mutation.mockReturnValue({
    toPromise: async () => ({
      ...queuedMove(),
    }),
  });
  await moveEntity({ type: 'DOCUMENT', id: 'entity' }, 'project');
  expect(mocks.mutation.mock.calls[0]?.[2]).toEqual({
    macroTraceParent: expect.anything(),
    optimisticMutation: { revalidations: UNMAINTAINED },
  });
  expect(mocks.refresh).not.toHaveBeenCalled();
});

it.each([
  { queued: true, cacheRejected: false, expected: [] },
  {
    queued: false,
    cacheRejected: false,
    expected: [[{ unmaintainedOnly: true }]],
  },
  {
    queued: false,
    cacheRejected: true,
    expected: [[{ unmaintainedOnly: false }]],
  },
])(
  'revalidates a cached move batch based on queue admission and effects ($queued, $cacheRejected)',
  async ({ queued, cacheRejected, expected }) => {
    const results = ['first', 'second'].map((id) => ({
      __typename: 'GraphqlMutationSuccess',
      effects: [
        {
          __typename: 'SoupUpdated',
          item: {
            __typename: 'GraphqlSoupDocument',
            entityType: 'DOCUMENT',
            id,
          },
        },
      ],
    }));
    const prediction = queued ? queuedMove() : undefined;
    mocks.mutation.mockReturnValue({
      toPromise: async () => ({
        ...prediction,
        data: { moveEntities: { results } },
        extensions: {
          ...prediction?.extensions,
          __macroNormalizedCache: {
            source: 'live-network',
            cacheEffectsApplied: !cacheRejected,
          },
        },
      }),
    });

    await expect(
      moveEntities([
        { entity: { type: 'DOCUMENT', id: 'first' }, projectId: null },
        { entity: { type: 'DOCUMENT', id: 'second' }, projectId: null },
      ])
    ).resolves.toEqual({ results, queued });
    expect(mocks.refresh.mock.calls).toMatchObject(expected);
  }
);

it.each([
  ['DOCUMENT', 'GraphqlSoupDocument'],
  ['PROJECT', 'GraphqlSoupProject'],
] as const)(
  'retains the %s copy identity when the cache rejected its row',
  async (type, __typename) => {
    mocks.mutation.mockReturnValue({
      toPromise: async () => ({
        data: {
          duplicateEntities: {
            results: [
              {
                __typename: 'GraphqlMutationSuccess',
                effects: [
                  {
                    __typename: 'SoupUpdated',
                    item: { __typename, id: 'copy' },
                  },
                ],
              },
            ],
          },
        },
        extensions: {
          __macroNormalizedCache: {
            source: 'live-network',
            cacheEffectsApplied: false,
          },
        },
      }),
    });

    const entity = { type, id: 'source' };
    await expect(duplicateEntities([{ entity }])).resolves.toMatchObject({
      copies: [{ copyId: 'copy' }],
    });
    expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ unmaintainedOnly: false })
    );
    await expect(duplicateEntity(entity)).resolves.toBe('copy');
  }
);

it('preserves a committed copy and its healthy sibling when an effect failed', async () => {
  mocks.mutation.mockReturnValue({
    toPromise: async () => ({
      data: {
        duplicateEntities: {
          results: [
            { __typename: 'GraphqlMutationSuccess', effects: [] },
            {
              __typename: 'GraphqlMutationSuccess',
              effects: [
                {
                  __typename: 'SoupUpdated',
                  item: { __typename: 'GraphqlSoupDocument', id: 'copied' },
                },
              ],
            },
          ],
        },
      },
      error: new CombinedError({
        graphQLErrors: [
          {
            message: 'post-commit hydration',
            path: ['duplicateEntities', 'results', 0, 'effects'],
          },
        ],
      }),
    }),
  });
  await expect(
    duplicateEntities([
      { entity: { type: 'DOCUMENT', id: 'first' } },
      { entity: { type: 'DOCUMENT', id: 'second' } },
    ])
  ).resolves.toMatchObject({
    copies: [
      { __typename: 'GraphqlMutationSuccess' },
      { __typename: 'GraphqlMutationSuccess', copyId: 'copied' },
    ],
  });
  expect(mocks.mutation).toHaveBeenCalledOnce();
  expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ unmaintainedOnly: false })
  );
});

it('publishes committed folder effects without needing a successful exchange read', async () => {
  const folder = {
    __typename: 'GraphqlSoupProject',
    entityType: 'PROJECT',
    id: 'folder',
    parentId: 'destination',
  };
  const effect = { __typename: 'SoupUpdated', item: folder };
  mocks.host.mockReturnValue(undefined);
  mocks.mutation.mockReturnValue({
    toPromise: async () => ({
      data: {
        moveEntities: {
          results: [
            { __typename: 'GraphqlMutationSuccess', effects: [effect] },
          ],
        },
      },
    }),
  });
  await moveEntities([
    { entity: { type: 'PROJECT', id: 'folder' }, projectId: 'destination' },
  ]);
  expect(mocks.publishFolders).toHaveBeenCalledExactlyOnceWith(
    [folder],
    expect.any(String)
  );
});

it.each(['root-only', 'missing', 'descendants-only'] as const)(
  'repairs Soup and Drive after a committed %s folder copy',
  async (response) => {
    const folder = { __typename: 'GraphqlSoupProject', id: 'copy' };
    mocks.mutation.mockReturnValue({
      toPromise: async () =>
        response !== 'missing'
          ? {
              data: {
                duplicateEntities: {
                  results: [
                    {
                      __typename: 'GraphqlMutationSuccess',
                      effects:
                        response === 'root-only'
                          ? [{ __typename: 'SoupUpdated', item: folder }]
                          : ['child-a', 'child-b'].map((id) => ({
                              __typename: 'SoupUpdated',
                              item: { __typename: 'GraphqlSoupDocument', id },
                            })),
                    },
                  ],
                },
              },
            }
          : {
              data: null,
              error: new CombinedError({
                graphQLErrors: [
                  {
                    message: 'post-commit hydration',
                    path: ['duplicateEntities', 'results', 0, 'effects'],
                  },
                ],
              }),
            },
    });
    await expect(
      duplicateEntities([{ entity: { type: 'PROJECT', id: 'source' } }])
    ).resolves.toMatchObject({
      copies: [{ __typename: 'GraphqlMutationSuccess' }],
    });
    expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        unmaintainedOnly: false,
        trace: expect.objectContaining({ run: expect.any(Function) }),
      })
    );
    expect(mocks.refreshFolders).toHaveBeenCalledExactlyOnceWith(
      mocks.refresh.mock.calls[0][0].trace
    );
  }
);

it.each([false, true])(
  'keeps copied subfolders without assigning one as the root, exchange reread %s',
  async (listsReadAgain) => {
    const folders = ['nested-a', 'nested-b'].map((id) => ({
      __typename: 'GraphqlSoupProject',
      id,
    }));
    const effects = folders.map((item) => ({
      __typename: 'SoupUpdated',
      item,
    }));
    mocks.readAgain.mockReturnValue(listsReadAgain);
    mocks.mutation.mockReturnValue({
      toPromise: async () => ({
        data: {
          duplicateEntities: {
            results: [{ __typename: 'GraphqlMutationSuccess', effects }],
          },
        },
        error: new CombinedError({
          graphQLErrors: [
            {
              message: 'Committed copy returned incomplete effects',
              path: ['duplicateEntities', 'results', 0, 'effects'],
            },
          ],
        }),
      }),
    });
    const result = await duplicateEntities([
      { entity: { type: 'PROJECT', id: 'source' } },
    ]);
    expect(result.copies).toEqual([
      { __typename: 'GraphqlMutationSuccess', effects, copyId: undefined },
    ]);
    expect(mocks.refresh.mock.calls).toMatchObject(
      listsReadAgain ? [] : [[{ unmaintainedOnly: false }]]
    );
    expect(mocks.refreshFolders).toHaveBeenCalledTimes(listsReadAgain ? 0 : 1);
    expect(mocks.publishFolders.mock.calls).toEqual(
      listsReadAgain ? [] : [[folders, expect.any(String)]]
    );
    await expect(
      duplicateEntity({ type: 'PROJECT', id: 'source' })
    ).rejects.toThrow('no copy identity');
  }
);

it('preserves HTTP 5xx failure for a copy with an effects-only error', async () => {
  const error = new CombinedError({
    response: new Response(null, { status: 503 }),
    graphQLErrors: [
      {
        message: 'effects failure',
        path: ['duplicateEntities', 'results', 0, 'effects'],
      },
    ],
  });
  mocks.mutation.mockReturnValue({
    toPromise: async () => ({ data: null, error }),
  });
  await expect(
    duplicateEntities([{ entity: { type: 'PROJECT', id: 'source' } }])
  ).rejects.toBe(error);
  expect(mocks.refresh).not.toHaveBeenCalled();
  expect(mocks.refreshFolders).not.toHaveBeenCalled();
});

it('repairs the catalog when a committed folder move has no effect', async () => {
  mocks.mutation.mockReturnValue({
    toPromise: async () => ({
      data: {
        moveEntities: {
          results: [{ __typename: 'GraphqlMutationSuccess', effects: [] }],
        },
      },
    }),
  });
  await moveEntities([
    { entity: { type: 'PROJECT', id: 'folder' }, projectId: null },
  ]);
  expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ unmaintainedOnly: false })
  );
  expect(mocks.refreshFolders).toHaveBeenCalledOnce();
});

it('repairs maintained Soup when a document move returns only a parent effect', async () => {
  mocks.mutation.mockReturnValue({
    toPromise: async () => ({
      data: {
        moveEntities: {
          results: [
            {
              __typename: 'GraphqlMutationSuccess',
              effects: [
                {
                  __typename: 'SoupUpdated',
                  item: {
                    __typename: 'GraphqlSoupProject',
                    entityType: 'PROJECT',
                    id: 'parent',
                  },
                },
              ],
            },
          ],
        },
      },
    }),
  });
  await moveEntities([
    { entity: { type: 'DOCUMENT', id: 'document' }, projectId: null },
  ]);
  expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ unmaintainedOnly: false })
  );
  expect(mocks.refreshFolders).not.toHaveBeenCalled();
});

it('keeps direct-only moves out of the Soup fallback', async () => {
  mocks.mutation.mockReturnValue({
    toPromise: async () => ({
      data: {
        moveEntities: {
          results: [{ __typename: 'GraphqlMutationSuccess', effects: [] }],
        },
      },
    }),
  });
  await moveEntities([
    { entity: { type: 'DATABASE', id: 'database' }, projectId: null },
  ]);
  expect(mocks.refresh).not.toHaveBeenCalled();
  expect(mocks.unmaintained).not.toHaveBeenCalled();
});

it.each([true, false])(
  'uses the uncached exchange receipt for batched moves and copies (%s)',
  async (listsReadAgain) => {
    mocks.host.mockReturnValue(undefined);
    mocks.readAgain.mockReturnValue(listsReadAgain);
    const entities = [
      { type: 'DOCUMENT', id: 'first' },
      { type: 'DOCUMENT', id: 'second' },
    ] as const;
    const results = entities.map(({ id }) => ({
      __typename: 'GraphqlMutationSuccess',
      effects: [
        {
          __typename: 'SoupUpdated',
          item: { __typename: 'GraphqlSoupDocument', id: `${id}-copy` },
        },
      ],
    }));
    mocks.mutation.mockReturnValue({
      toPromise: async () => ({
        data: {
          moveEntities: { results },
          duplicateEntities: { results },
        },
      }),
    });

    await moveEntities(entities.map((entity) => ({ entity, projectId: null })));
    expect(mocks.refresh.mock.calls).toMatchObject(
      listsReadAgain ? [] : [[{ unmaintainedOnly: false }]]
    );
    mocks.refresh.mockClear();

    const copies = await duplicateEntities(
      entities.map((entity) => ({ entity }))
    );
    expect(copies.listsReadAgain).toBe(listsReadAgain);
    expect(copies.copies).toMatchObject([
      { copyId: 'first-copy' },
      { copyId: 'second-copy' },
    ]);
    expect(mocks.refresh.mock.calls).toMatchObject(
      listsReadAgain ? [] : [[{ unmaintainedOnly: false }]]
    );
  }
);

it.each([
  {
    description: 'chat',
    entity: { type: 'CHAT' as const, id: 'chat' },
    items: [{ __typename: 'GraphqlSoupChat', id: 'chat', projectId: 'parent' }],
    restoredKeys: ['GraphqlSoupChat:chat'],
  },
  {
    description: 'folder',
    entity: { type: 'PROJECT' as const, id: 'folder' },
    items: [
      {
        __typename: 'GraphqlSoupDocument',
        id: 'nested-document',
        projectId: 'nested-folder',
      },
      {
        __typename: 'GraphqlSoupProject',
        id: 'nested-folder',
        parentId: 'folder',
      },
      { __typename: 'GraphqlSoupProject', id: 'folder', parentId: 'parent' },
    ],
    restoredKeys: [
      'GraphqlSoupProject:folder',
      'GraphqlSoupProject:nested-folder',
      'GraphqlSoupDocument:nested-document',
    ],
  },
  {
    description: 'folder with an omitted intermediate folder',
    entity: { type: 'PROJECT' as const, id: 'folder' },
    effectsError: new CombinedError({
      graphQLErrors: [
        {
          message: 'A changed item could not be read back',
          path: ['restoreEntities', 'results', 0, 'effects'],
        },
      ],
    }),
    items: [
      {
        __typename: 'GraphqlSoupDocument',
        id: 'nested-document',
        projectId: 'missing-folder',
      },
      {
        __typename: 'GraphqlSoupChat',
        id: 'nested-chat',
        projectId: 'missing-folder',
      },
      { __typename: 'GraphqlSoupProject', id: 'folder', parentId: 'parent' },
    ],
    restoredKeys: [
      'GraphqlSoupProject:folder',
      'GraphqlSoupDocument:nested-document',
      'GraphqlSoupChat:nested-chat',
    ],
  },
])(
  'publishes only restored identities for a sibling-tab $description restore',
  async ({ entity, items, restoredKeys, effectsError }) => {
    queryClient.setQueryData(authKeys.userInfo.queryKey, {
      id: 'viewer',
      authenticated: true,
    });
    const parentKey = 'GraphqlSoupProject:parent';
    const parent = createGraphqlSoupDeletion([parentKey]);
    const restored = createGraphqlSoupDeletion(restoredKeys);
    const dispatchedAt = soupOperationTime();
    parent.markDispatched(parentKey, dispatchedAt);
    for (const key of restoredKeys) restored.markDispatched(key, dispatchedAt);
    const peer = new BroadcastChannel('macro:soup-restore');
    const send = peer.postMessage.bind(peer);
    const broadcast = vi
      .spyOn(BroadcastChannel.prototype, 'postMessage')
      .mockImplementation(send);
    mocks.readAgain.mockReturnValue(Boolean(effectsError));
    mocks.mutation.mockReturnValue({
      toPromise: async () => ({
        error: effectsError,
        data: {
          restoreEntities: {
            results: [
              {
                __typename: 'GraphqlMutationSuccess',
                effects: [
                  {
                    __typename: 'SoupUpdated',
                    item: { __typename: 'GraphqlSoupProject', id: 'parent' },
                  },
                  ...items.map((item) => ({ __typename: 'SoupUpdated', item })),
                ],
              },
            ],
          },
        },
      }),
    });
    try {
      await restoreEntity(entity);
      expect(broadcast).toHaveBeenCalledExactlyOnceWith({
        viewerId: 'viewer',
        startedAt: expect.any(Number),
        keys: restoredKeys,
      });
      await vi.waitFor(() => expect(restored.keys()).toEqual([]));
      expect(parent.keys()).toEqual([parentKey]);
      if (effectsError) expect(mocks.refresh).not.toHaveBeenCalled();
    } finally {
      broadcast.mockRestore();
      peer.close();
      parent.release();
      restored.release();
    }
  }
);

it('shows a confirmed restore immediately while retaining unrelated and newer deletes', async () => {
  mocks.refresh.mockReturnValue(new Promise<void>(() => {}));
  const earlier = createGraphqlSoupDeletion([
    'GraphqlSoupDocument:restored',
    'GraphqlSoupDocument:sibling',
    'GraphqlSoupChat:restored',
  ]);
  for (const key of earlier.keys())
    earlier.markDispatched(key, soupOperationTime());
  earlier.settle(earlier.keys());
  let finish!: () => void;
  const network = new Promise<void>((resolve) => {
    finish = resolve;
  });
  mocks.mutation.mockReturnValue({
    toPromise: async () => {
      await network;
      return {
        data: {
          restoreEntities: {
            results: [
              {
                __typename: 'GraphqlMutationSuccess',
                effects: [
                  {
                    __typename: 'SoupUpdated',
                    item: { __typename: 'GraphqlSoupDocument', id: 'restored' },
                  },
                ],
              },
            ],
          },
        },
      };
    },
  });
  const restore = restoreEntity({ type: 'DOCUMENT', id: 'restored' });
  const newer = createGraphqlSoupDeletion(['GraphqlSoupDocument:restored']);
  newer.markDispatched('GraphqlSoupDocument:restored', soupOperationTime());
  newer.settle(['GraphqlSoupDocument:restored']);
  try {
    finish();
    await restore;
    expect(earlier.keys()).toEqual([
      'GraphqlSoupDocument:sibling',
      'GraphqlSoupChat:restored',
    ]);
    expect(newer.keys()).toEqual(['GraphqlSoupDocument:restored']);
  } finally {
    earlier.release();
    newer.release();
  }
});

it('shows the restored rows the server returned when another could not be read back', async () => {
  mocks.refresh.mockReturnValue(new Promise<void>(() => {}));
  const deletion = createGraphqlSoupDeletion([
    'GraphqlSoupProject:restored',
    'GraphqlSoupDocument:child',
    'GraphqlSoupDocument:unreadable',
  ]);
  const dispatchedAt = soupOperationTime();
  for (const key of deletion.keys()) deletion.markDispatched(key, dispatchedAt);
  deletion.settle(deletion.keys());
  mocks.mutation.mockReturnValue({
    toPromise: async () => ({
      data: {
        restoreEntities: {
          results: [
            {
              __typename: 'GraphqlMutationSuccess',
              effects: [
                {
                  __typename: 'SoupUpdated',
                  item: { __typename: 'GraphqlSoupDocument', id: 'child' },
                },
              ],
            },
          ],
        },
      },
      error: new CombinedError({
        graphQLErrors: [
          {
            message: 'A changed item could not be read back',
            path: ['restoreEntities', 'results', 0, 'effects', 1, 'item'],
          },
        ],
      }),
    }),
  });
  try {
    await restoreEntity({ type: 'PROJECT', id: 'restored' });
    expect(deletion.keys()).toEqual(['GraphqlSoupDocument:unreadable']);
    expect(mocks.refresh).toHaveBeenCalledWith({
      unmaintainedOnly: false,
    });
  } finally {
    deletion.release();
  }
});

it('keeps prior deletion markers when the server refuses restoration', async () => {
  mocks.refresh.mockReturnValue(new Promise<void>(() => {}));
  const deletion = createGraphqlSoupDeletion(['GraphqlSoupDocument:deleted']);
  deletion.markDispatched('GraphqlSoupDocument:deleted', soupOperationTime());
  deletion.settle(['GraphqlSoupDocument:deleted']);
  mocks.mutation.mockReturnValue({
    toPromise: async () => ({
      data: {
        restoreEntities: {
          results: [
            {
              __typename: 'GraphqlMutationError',
              errorCode: 'FORBIDDEN',
              message: 'Denied',
            },
          ],
        },
      },
    }),
  });
  try {
    await expect(
      restoreEntity({ type: 'DOCUMENT', id: 'deleted' })
    ).rejects.toBeDefined();
    expect(deletion.keys()).toEqual(['GraphqlSoupDocument:deleted']);
  } finally {
    deletion.release();
  }
});

it.each([
  ['document', 'DOCUMENT'],
  ['chat', 'CHAT'],
  ['project', 'PROJECT'],
  ['email', 'EMAIL_THREAD'],
  ['call', 'CALL'],
] as const)(
  'updates %s permissions with enum translation and explicit revocation',
  async (type, gqlType) => {
    const result = await updateEntitySharePolicy(type, 'entity', {
      linkShare: null,
      linkShareAccessLevel: null,
      teamShareAccessLevel: 'view',
      channelSharePermissions: [
        { operation: 'add', channelId: 'a', accessLevel: 'view' },
        { operation: 'replace', channelId: 'b', accessLevel: 'edit' },
        { operation: 'remove', channelId: 'c' },
      ],
    });
    expect(result.isOk()).toBe(true);
    expect(mocks.mutation).toHaveBeenCalledWith(
      UpdateEntitySharePoliciesDocument,
      {
        inputs: [
          {
            entity: { type: gqlType, id: 'entity' },
            policy: {
              linkShare: null,
              linkShareAccessLevel: null,
              teamShareAccessLevel: 'VIEW',
              channelSharePermissions: [
                { operation: 'ADD', channelId: 'a', accessLevel: 'VIEW' },
                { operation: 'REPLACE', channelId: 'b', accessLevel: 'EDIT' },
                { operation: 'REMOVE', channelId: 'c', accessLevel: undefined },
              ],
            },
          },
        ],
      },
      // The request and cache writes join the `entity.*` span's trace.
      { macroTraceParent: expect.anything() }
    );
    expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith({
      unmaintainedOnly: true,
    });
  }
);

it('leaves omitted sharing fields absent on the wire', async () => {
  await updateEntitySharePolicy('document', 'entity', {
    teamShareAccessLevel: null,
  });
  expect(JSON.parse(JSON.stringify(mocks.mutation.mock.calls[0][1]))).toEqual({
    inputs: [
      {
        entity: { type: 'DOCUMENT', id: 'entity' },
        policy: { teamShareAccessLevel: null },
      },
    ],
  });
});

it('excludes unsupported kinds from the GraphQL share policy', () => {
  expect(usesGraphqlSharePolicy('document')).toBe(true);
  for (const kind of [
    'agent_session',
    'initiative',
    'database',
    'form',
    'crm_pipeline',
    'channel',
  ])
    expect(usesGraphqlSharePolicy(kind)).toBe(false);
});

it.each([
  {},
  { data: { moveEntities: { results: [] } } },
  {
    data: {
      moveEntities: {
        results: [
          {
            __typename: 'GraphqlMutationError',
            errorCode: 'NOT_FOUND',
            message: 'Missing',
          },
        ],
      },
    },
  },
  { error: new CombinedError({ networkError: new Error('Connection lost') }) },
])(
  'rejects missing or failed results without refreshing: %j',
  async (response) => {
    mocks.mutation.mockReturnValue({ toPromise: async () => response });
    await expect(
      moveEntity({ type: 'DOCUMENT', id: 'entity' }, null)
    ).rejects.toBeDefined();
    expect(mocks.mutation).toHaveBeenCalledOnce();
    expect(mocks.refresh).not.toHaveBeenCalled();
  }
);

it('preserves a sharing domain refusal as a failed result', async () => {
  mocks.mutation.mockReturnValue({
    toPromise: async () => ({
      data: {
        updateEntitySharePolicies: {
          results: [
            {
              __typename: 'GraphqlMutationError',
              errorCode: 'FORBIDDEN',
              message: 'Denied',
            },
          ],
        },
      },
    }),
  });
  const result = await updateEntitySharePolicy('document', 'entity', {
    teamShareAccessLevel: 'edit',
  });
  expect(result.isErr() && result.error).toEqual([
    { code: 'FORBIDDEN', message: 'Denied' },
  ]);
  expect(mocks.refresh).not.toHaveBeenCalled();
});

it('never mistakes a source or parent patch for the duplicated entity', async () => {
  mocks.mutation.mockReturnValue({
    toPromise: async () => ({
      data: {
        duplicateEntities: {
          results: [
            {
              __typename: 'GraphqlMutationSuccess',
              effects: [
                {
                  __typename: 'SoupUpdated',
                  item: { __typename: 'GraphqlSoupProject', id: 'parent' },
                },
                {
                  __typename: 'SoupUpdated',
                  item: { __typename: 'GraphqlSoupDocument', id: 'source' },
                },
              ],
            },
          ],
        },
      },
    }),
  });
  await expect(
    duplicateEntity({ type: 'DOCUMENT', id: 'source' })
  ).rejects.toThrow('no copy identity');
  expect(mocks.mutation).toHaveBeenCalledOnce();
});

it.each([
  [
    'trash',
    () => trashEntity({ type: 'DOCUMENT', id: 'entity' }),
    'trashEntities',
  ],
  [
    'move',
    () => moveEntity({ type: 'DOCUMENT', id: 'entity' }, 'project'),
    'moveEntities',
  ],
])(
  'reads every list in its own order when the exchange could not, after a %s without a live cache',
  async (_, write, field) => {
    mocks.host.mockReturnValue(undefined);
    mocks.readAgain.mockReturnValue(false);
    mocks.mutation.mockReturnValue({
      toPromise: async () => ({
        data: {
          [field]: {
            results: [{ __typename: 'GraphqlMutationSuccess', effects: [] }],
          },
        },
      }),
    });
    await write();
    expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith({
      unmaintainedOnly: false,
    });
  }
);

it('reads the lists itself after a move the queue refused and sent directly', async () => {
  mocks.mutation.mockReturnValue({
    toPromise: async () =>
      withOptimisticMutationDisposition(
        {
          operation: { context: {} },
          data: {
            moveEntities: {
              results: [{ __typename: 'GraphqlMutationSuccess', effects: [] }],
            },
          },
        } as never,
        { kind: 'committed' }
      ),
  });
  await moveEntity({ type: 'DOCUMENT', id: 'entity' }, 'project');
  expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith({
    unmaintainedOnly: true,
  });
});
