import { QueryClient } from '@tanstack/solid-query';
import { NIL } from 'uuid';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mountEmailMutation } from './tests/mutation';

const mocks = vi.hoisted(() => ({
  cacheEnabled: true,
  client: undefined as unknown,
  getCacheHost: vi.fn(),
  getLabels: vi.fn(),
  graphqlMutation: vi.fn(),
  initializeCache: vi.fn(),
}));
vi.mock('@service-email/client', () => ({
  emailClient: { getUserLabels: mocks.getLabels },
}));
vi.mock('../client', () => ({
  get queryClient() {
    return client;
  },
}));
vi.mock('../soup/cache', () => ({ refetchSoupEntity: vi.fn() }));
vi.mock('../soup/normalized-cache', () => ({ invalidateAllSoup: vi.fn() }));
vi.mock('../undo', () => ({ useUndoableMutation: vi.fn() }));
vi.mock('./graphql/thread', () => ({
  createGraphqlEmailThreadQuery: vi.fn(),
  fetchGraphqlEmailThread: vi.fn(),
  mapGraphqlThreadError: vi.fn(),
}));
vi.mock('@app/lib/analytics/analytics-context', () => ({
  useAnalytics: () => ({ track: vi.fn() }),
}));
vi.mock('@core/component/Toast/Toast', () => ({ toast: { failure: vi.fn() } }));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlCacheHost: mocks.getCacheHost,
  getGraphqlSoupClient: () =>
    mocks.client ?? { mutation: mocks.graphqlMutation },
  graphqlCacheEnabled: () => mocks.cacheEnabled,
  initializeGraphqlSoupCache: mocks.initializeCache,
}));

import { predictOptimisticMutation } from '@graphql-cache/exchange/optimistic-resolvers';
import type { MutationSettlement } from '@graphql-cache/protocol';
import {
  MarkEmailThreadSeenDocument,
  MarkEmailThreadSeenWithMessagesDocument,
  MarkEmailThreadUnreadDocument,
  SoupDocument,
} from '@service-storage/graphql/generated/graphql';
import { soupOptimisticResolvers } from '../optimistic-resolvers';
import { registerGraphqlSoupRevalidations } from '../soup/graphql/active-queries';
import { createRevalidatingClient } from '../soup/graphql/revalidating-client.test-helpers';
import { emailKeys } from './keys';
import { markEmailThreadSeen, markEmailThreadUnread } from './read-state';
import {
  trackExternalThreadArchive,
  useMarkThreadAsSeenMutation,
  useMarkThreadAsUnreadMutation,
} from './thread';

let client: QueryClient;

function hasReadPatch(value: unknown, isRead: boolean): boolean {
  if (!value || typeof value !== 'object') return false;
  if (Array.isArray(value))
    return value.some((item) => hasReadPatch(item, isRead));
  const record = value as Record<string, unknown>;
  return (
    (record.__typename === 'GraphqlSoupEmailThread' &&
      record.id === 'thread' &&
      record.isRead === isRead) ||
    Object.values(record).some((item) => hasReadPatch(item, isRead))
  );
}

beforeEach(() => {
  vi.resetAllMocks();
  mocks.cacheEnabled = true;
  mocks.client = undefined;
  client = new QueryClient({ defaultOptions: { mutations: { retry: false } } });
  client.setQueryData(emailKeys.labels.queryKey, {
    labels: [
      { id: 'unread-label', linkId: 'inbox', providerLabelId: 'UNREAD' },
    ],
  });
});
afterEach(() => client.clear());

describe('external archive disposition', () => {
  it.each(['queued', 'committed', 'failed'] as const)(
    'reads previews again only once a %s archive can be reconciled',
    async (disposition) => {
      const invalidate = vi.spyOn(client, 'invalidateQueries');
      await trackExternalThreadArchive(
        disposition === 'failed'
          ? Promise.reject(new Error('archive failed'))
          : Promise.resolve(disposition)
      );
      expect(invalidate).toHaveBeenCalledTimes(
        disposition === 'queued' ? 0 : 1
      );
    }
  );
});

describe('email read state with GraphQL Soup', () => {
  it('waits for the cache owner before marking unread cards in a read thread', async () => {
    const owner = Promise.withResolvers<void>();
    mocks.initializeCache.mockReturnValue(owner.promise);
    mocks.graphqlMutation.mockReturnValue({
      toPromise: async () => ({
        data: { markEmailThreadSeen: { id: 'thread', isRead: true } },
      }),
    });

    const write = markEmailThreadSeen({
      threadId: 'thread',
      unread: false,
      shownUnreadMessageIds: ['message'],
    });
    expect(mocks.initializeCache).toHaveBeenCalledOnce();
    expect(mocks.graphqlMutation).not.toHaveBeenCalled();
    owner.resolve();
    await write;
    expect(mocks.graphqlMutation).toHaveBeenCalledWith(
      MarkEmailThreadSeenWithMessagesDocument,
      { input: { threadId: 'thread' } },
      expect.objectContaining({
        normalizedCacheOptimistic: expect.objectContaining({
          optimisticResponse: {
            markEmailThreadSeen: {
              __typename: 'GraphqlSoupEmailThread',
              id: 'thread',
              isRead: true,
              messages: [
                {
                  __typename: 'GraphqlSoupEmailMessage',
                  id: 'message',
                  isRead: true,
                },
              ],
            },
          },
        }),
      })
    );
  });

  // The cache keeps message read flags from the thread's earlier reads, so a
  // revisit would open mail the mark read as unread.
  it.each([
    ['an unread', true, MarkEmailThreadSeenWithMessagesDocument],
    ['a read', false, MarkEmailThreadSeenDocument],
  ] as const)(
    "marking %s thread read asks for its messages' read flags only then",
    async (_case, unread, expected) => {
      mocks.graphqlMutation.mockReturnValue({
        toPromise: async () => ({
          data: {
            markEmailThreadSeen: { id: 'thread', isRead: true, messages: [] },
          },
        }),
      });

      await markEmailThreadSeen({ threadId: 'thread', unread });

      const [document, variables] = mocks.graphqlMutation.mock.calls[0];
      expect(document).toBe(expected);
      const predicted = predictOptimisticMutation(
        soupOptimisticResolvers,
        document,
        variables
      )?.response;
      expect(hasReadPatch(predicted, true)).toBe(true);
      // The thread a row is opening still shows its unread mail as unread.
      expect(JSON.stringify(predicted)).not.toContain(
        'GraphqlSoupEmailMessage'
      );
    }
  );

  it('retains a queued refusal that arrives before the admission result', async () => {
    let reportSettlement!: (settlement: MutationSettlement) => void;
    const stop = vi.fn();
    const stopGeneration = vi.fn();
    mocks.getCacheHost.mockReturnValue({
      onMutationSettled: (listener: typeof reportSettlement) => {
        reportSettlement = listener;
        return stop;
      },
      onCacheGenerationChanged: () => stopGeneration,
    });
    mocks.graphqlMutation.mockImplementation((_document, _params, context) => ({
      toPromise: async () => {
        reportSettlement({
          transactionId: 'other',
          mutationUuid: 'another-write',
          status: 'committed',
        });
        reportSettlement({
          transactionId: 'unread',
          mutationUuid: context.optimisticMutation.uuid,
          status: 'permanently-failed',
          error: 'refused by the mailbox',
        });
        return {
          extensions: {
            normalizedCacheMutationDisposition: {
              kind: 'queued',
              transactionId: 'unread',
            },
          },
        };
      },
    }));

    const result = await markEmailThreadUnread({ threadId: 'thread' }, true);

    if (result.kind !== 'queued') throw new Error('expected a queued write');
    await expect(result.settlement).resolves.toBe('permanently-failed');
    expect(stop).toHaveBeenCalledOnce();
    expect(stopGeneration).toHaveBeenCalledOnce();
  });

  it.each([true, false])(
    'propagates isRead=%s before the request settles',
    async (read) => {
      // Spam and Trash are server pages the cache cannot keep current.
      const folder = { input: { initial: { emailView: 'SPAM' } } };
      const unregisterFolder = registerGraphqlSoupRevalidations(() => [
        { document: SoupDocument, variables: folder },
      ]);
      let finish!: () => void;
      const network = new Promise<void>((resolve) => {
        finish = resolve;
      });
      // The call supplies variables; the shared registry supplies the optimistic fields.
      mocks.graphqlMutation.mockReturnValue({
        toPromise: async () => {
          await network;
          return {
            data: read
              ? { markEmailThreadSeen: { id: 'thread', isRead: true } }
              : { markEmailThreadUnread: { id: 'thread', isRead: false } },
          };
        },
      });
      const mutation = mountEmailMutation(
        () =>
          read
            ? useMarkThreadAsSeenMutation()
            : useMarkThreadAsUnreadMutation(),
        client
      );
      const result = mutation.mutateAsync({
        threadId: 'thread',
        unread: false,
      });
      try {
        await vi.waitFor(() =>
          expect(mocks.graphqlMutation).toHaveBeenCalledOnce()
        );
        expect(mutation.isPending).toBe(true);
        const [document, variables] = mocks.graphqlMutation.mock.calls[0];
        expect(document).toBe(
          read ? MarkEmailThreadSeenDocument : MarkEmailThreadUnreadDocument
        );
        expect(variables).toEqual({
          input: { threadId: 'thread' },
        });
        expect(
          hasReadPatch(
            predictOptimisticMutation(
              soupOptimisticResolvers,
              document,
              variables
            )?.response,
            read
          ),
          'A legacy Soup patch does not update GraphqlSoupEmailThread.isRead'
        ).toBe(true);
      } finally {
        finish();
        await result;
        unregisterFolder();
      }
      // Shared-cache lists stay local; the folder pages are read again with
      // the write, not by a separate refetch.
      expect(
        mocks.graphqlMutation.mock.calls[0][2].optimisticMutation.revalidations
      ).toEqual([{ document: SoupDocument, variables: folder }]);
    }
  );

  it.each(['missing', 'stale'] as const)(
    'starts unread optimism without fetching %s labels',
    async (labelsState) => {
      if (labelsState === 'missing') {
        client.removeQueries({ queryKey: emailKeys.labels.queryKey });
      } else {
        client.setQueryData(
          emailKeys.labels.queryKey,
          { labels: [] },
          {
            updatedAt: Date.now() - 10 * 60 * 1000,
          }
        );
      }
      let finish!: () => void;
      const network = new Promise<void>((resolve) => {
        finish = resolve;
      });
      // A label request would block forever. The GraphQL path must not need it.
      mocks.getLabels.mockReturnValue(new Promise(() => {}));
      mocks.graphqlMutation.mockReturnValue({
        toPromise: async () => {
          await network;
          return {
            data: { markEmailThreadUnread: { id: 'thread', isRead: false } },
          };
        },
      });
      const mutation = mountEmailMutation(
        useMarkThreadAsUnreadMutation,
        client
      );
      const result = mutation.mutateAsync({ threadId: 'thread' });
      try {
        await vi.waitFor(() =>
          expect(mocks.graphqlMutation).toHaveBeenCalledOnce()
        );
        const [document, variables] = mocks.graphqlMutation.mock.calls[0];
        expect(document).toBe(MarkEmailThreadUnreadDocument);
        expect(variables).toEqual({ input: { threadId: 'thread' } });
        expect(
          hasReadPatch(
            predictOptimisticMutation(
              soupOptimisticResolvers,
              document,
              variables
            )?.response,
            false
          )
        ).toBe(true);
        expect(mutation.isPending).toBe(true);
        expect(mocks.getLabels).not.toHaveBeenCalled();
      } finally {
        finish();
        await result;
      }
    }
  );

  it.each([useMarkThreadAsSeenMutation, useMarkThreadAsUnreadMutation])(
    'reads a mounted list once after the write without the normalized cache',
    async (useMutation) => {
      mocks.cacheEnabled = false;
      const server = createRevalidatingClient(() => ({
        markEmailThreadSeen: {
          __typename: 'GraphqlSoupEmailThread',
          id: 'thread',
          isRead: true,
        },
        markEmailThreadUnread: {
          __typename: 'GraphqlSoupEmailThread',
          id: 'thread',
          isRead: false,
        },
      }));
      mocks.client = server.client;
      const list = await server.mount(SoupDocument, {
        input: { initial: { limit: 50 } },
      });
      try {
        const mutation = mountEmailMutation(() => useMutation(), client);
        await mutation.mutateAsync({ threadId: 'thread', unread: false });
        // The client's exchange read the list before the write settled;
        // nothing reads it a second time.
        expect(server.reads('Soup')).toBe(2);
      } finally {
        list.unsubscribe();
      }
    }
  );

  it.each([useMarkThreadAsSeenMutation, useMarkThreadAsUnreadMutation])(
    'reads no list that rules email out after a read-state write',
    async (useMutation) => {
      const inbox = { input: { initial: { emailView: 'INBOX', limit: 50 } } };
      // Project recents rule email out; a read state cannot change them.
      const projectFilters = {
        emailFilter: { tree: { literal: { threadId: NIL } } },
        initiativeFilter: { literal: { id: 'project' } },
      };
      const unregisterInbox = registerGraphqlSoupRevalidations(
        () => [{ document: SoupDocument, variables: inbox }],
        undefined,
        () => false,
        () => inbox.input.initial
      );
      const unregisterProjects = registerGraphqlSoupRevalidations(
        () => [
          {
            document: SoupDocument,
            variables: { input: { initial: { filters: projectFilters } } },
          },
        ],
        undefined,
        () => false,
        () => projectFilters
      );
      mocks.graphqlMutation.mockReturnValue({
        toPromise: async () => ({
          extensions: {
            normalizedCacheMutationDisposition: {
              kind: 'queued',
              transactionId: 'tx',
            },
          },
        }),
      });
      try {
        const mutation = mountEmailMutation(() => useMutation(), client);
        await mutation.mutateAsync({ threadId: 'thread', unread: false });
        expect(
          mocks.graphqlMutation.mock.calls[0][2].optimisticMutation
            .revalidations
        ).toEqual([{ document: SoupDocument, variables: inbox }]);
      } finally {
        unregisterInbox();
        unregisterProjects();
      }
    }
  );

  it.each([useMarkThreadAsSeenMutation, useMarkThreadAsUnreadMutation])(
    'queues an offline write that reads only unmaintained lists on replay',
    async (useMutation) => {
      const variables = { input: { initial: { limit: 50 } } };
      const grouped = { input: { initial: { limit: 20 } } };
      const unregisterMaintained = registerGraphqlSoupRevalidations(
        () => [{ document: SoupDocument, variables }],
        undefined,
        () => true
      );
      const unregisterGrouped = registerGraphqlSoupRevalidations(() => [
        { document: SoupDocument, variables: grouped },
      ]);
      mocks.graphqlMutation.mockReturnValue({
        toPromise: async () => ({
          extensions: {
            normalizedCacheMutationDisposition: {
              kind: 'queued',
              transactionId: 'tx',
            },
          },
        }),
      });
      try {
        const mutation = mountEmailMutation(() => useMutation(), client);
        await mutation.mutateAsync({ threadId: 'thread', unread: false });
        // Replay commits the record, which the maintained list reads; only
        // the list the cache cannot keep current is read again.
        expect(
          mocks.graphqlMutation.mock.calls[0][2].optimisticMutation
            .revalidations
        ).toEqual([{ document: SoupDocument, variables: grouped }]);
      } finally {
        unregisterMaintained();
        unregisterGrouped();
      }
    }
  );
});
