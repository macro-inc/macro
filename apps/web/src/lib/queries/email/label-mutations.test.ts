import { optimisticContextOf } from '@graphql-cache/exchange/optimistic';
import { UpdateEmailThreadLabelDocument } from '@service-storage/graphql/generated/graphql';
import { QueryClient } from '@tanstack/solid-query';
import { CombinedError, createRequest, makeOperation } from '@urql/core';
import { ok } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { mountEmailMutation } from './tests/mutation';

const mocks = vi.hoisted(() => ({
  mutation: vi.fn(),
  deleteLabel: vi.fn(),
  deleteRecords: vi.fn(),
  current: true,
  generation: 'session',
}));
vi.mock('@app/lib/urql-solid/authorization', () => ({
  crmSnapshotAuthorization: () => ({ epoch: 'session' }),
}));
vi.mock('@service-email/client', () => ({
  emailClient: { deleteLabel: mocks.deleteLabel },
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({ mutation: mocks.mutation }),
  getGraphqlCacheHost: () => ({ deleteRecords: mocks.deleteRecords }),
}));
vi.mock('@graphql-cache/exchange/external-writes', () => ({
  recordExternalWrite: vi.fn(),
}));
vi.mock('@graphql-cache/session-generation', () => ({
  cacheSessionGeneration: {
    capture: () => mocks.generation,
    isCurrent: (g: string) => g === mocks.generation,
  },
}));
vi.mock('../auth/use-query-account', () => ({
  useQueryAccount: () => () => ({ userId: 'viewer', session: 1 }),
}));
vi.mock('../auth/account-scope', () => ({
  assertQueryAccount: vi.fn(),
  isCurrentQueryAccount: () => mocks.current,
  mutationQueryAccount: () => ({ userId: 'viewer', session: 1 }),
}));
vi.mock('../client', () => ({
  get queryClient() {
    return client;
  },
}));
vi.mock('./list-revalidations', () => ({
  getEmailListRevalidations: () => [],
}));

import { useEmailLabelMutation } from './label-mutations';

let client: QueryClient;
beforeEach(() => {
  vi.clearAllMocks();
  mocks.current = true;
  mocks.generation = 'session';
  client = new QueryClient({ defaultOptions: { mutations: { retry: false } } });
  mocks.deleteLabel.mockResolvedValue(ok({}));
  mocks.deleteRecords.mockResolvedValue({});
});

describe('label mutation settlement', () => {
  it.each([true, false])(
    'queues relative assignment %s without replacing other labels',
    async (value) => {
      mocks.mutation.mockReturnValue({
        toPromise: async () => ({
          extensions: {
            normalizedCacheMutationDisposition: {
              kind: 'queued',
              transactionId: 'queued',
            },
          },
        }),
      });
      const mutation = mountEmailMutation(useEmailLabelMutation, client);
      expect(
        await mutation.mutateAsync({
          kind: 'assign',
          linkId: 'inbox',
          threadId: 'thread',
          labelId: 'label',
          value,
        })
      ).toBe('pending');
      const [document, variables, context] = mocks.mutation.mock.calls[0];
      const recipe = optimisticContextOf(
        makeOperation('mutation', createRequest(document, variables), {
          url: 'http://test.invalid',
          ...context,
        })
      );
      expect(recipe?.optimisticResponse).toEqual({
        updateEmailThreadLabel: {
          __typename: 'GraphqlSoupEmailThread',
          id: 'thread',
        },
      });
      expect(recipe?.linkPatches).toMatchObject([
        {
          operation: {
            kind: value ? 'prependUnique' : 'remove',
            entityKey: 'GraphqlSoupEmailLabel:label',
          },
        },
      ]);
      expect(document).toBe(UpdateEmailThreadLabelDocument);
    }
  );
  it('preserves a permanent GraphQL rejection code', async () => {
    mocks.mutation.mockReturnValue({
      toPromise: async () => ({
        error: new CombinedError({
          graphQLErrors: [
            { message: 'Write refused', extensions: { code: 'FORBIDDEN' } },
          ],
        }),
      }),
    });
    const mutation = mountEmailMutation(useEmailLabelMutation, client);
    await expect(
      mutation.mutateAsync({
        kind: 'assign',
        linkId: 'inbox',
        threadId: 'thread',
        labelId: 'label',
        value: true,
      })
    ).rejects.toMatchObject({
      errors: [{ code: 'FORBIDDEN', message: 'Write refused' }],
    });
  });
  it('tombstones exactly the deleted label after acceptance', async () => {
    const mutation = mountEmailMutation(useEmailLabelMutation, client);
    expect(
      await mutation.mutateAsync({
        kind: 'delete',
        linkId: 'inbox',
        labelId: 'label',
      })
    ).toBe('saved');
    expect(mocks.deleteRecords).toHaveBeenCalledWith(
      ['GraphqlSoupEmailLabel:label'],
      'session'
    );
  });
  it('does not touch a replacement account cache', async () => {
    mocks.deleteLabel.mockImplementation(async () => {
      mocks.current = false;
      mocks.generation = 'next';
      return ok({});
    });
    const mutation = mountEmailMutation(useEmailLabelMutation, client);
    await mutation.mutateAsync({
      kind: 'delete',
      linkId: 'inbox',
      labelId: 'label',
    });
    expect(mocks.deleteRecords).not.toHaveBeenCalled();
  });
  it('keeps an accepted deletion successful when cache cleanup fails', async () => {
    mocks.deleteRecords.mockRejectedValue(new Error('Cache unavailable'));
    const mutation = mountEmailMutation(useEmailLabelMutation, client);
    expect(
      await mutation.mutateAsync({
        kind: 'delete',
        linkId: 'inbox',
        labelId: 'label',
      })
    ).toBe('saved');
    expect(mocks.deleteLabel).toHaveBeenCalledTimes(1);
  });
});
