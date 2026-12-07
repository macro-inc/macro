import { beforeEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  query: vi.fn(),
  onPersistence: () => {},
  persistence: undefined as Promise<unknown> | undefined,
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({ query: mocks.query }),
}));
vi.mock('@graphql-cache/exchange/normalized-cache-exchange', () => ({
  normalizedCacheResultMetadata: () => {
    mocks.onPersistence();
    return mocks.persistence
      ? { source: 'live-network', persistence: mocks.persistence }
      : undefined;
  },
}));
vi.mock('../auth/account-scope', () => ({ assertQueryAccount: vi.fn() }));

import { emailUserLabelsQueryOptions } from './labels';

const read = () =>
  emailUserLabelsQueryOptions(undefined, true).queryFn({
    signal: new AbortController().signal,
  });
beforeEach(() => {
  mocks.persistence = undefined;
  mocks.onPersistence = () => {};
  mocks.query.mockClear().mockReturnValue({
    toPromise: async () => ({
      data: {
        user: {
          emailLabels: [
            {
              id: 'label',
              linkId: 'inbox',
              providerLabelId: 'provider',
              name: 'Customers',
              createdAt: '2026-01-01T00:00:00Z',
              type: 'user',
              messageListVisibility: 'hide',
              labelListVisibility: 'label_show_if_unread',
            },
          ],
        },
      },
    }),
  });
});
it('keeps the existing catalog shape while normalizing provider labels', async () => {
  expect((await read()).labels[0]).toMatchObject({
    id: 'label',
    type: 'User',
    messageListVisibility: 'Hide',
    labelListVisibility: 'LabelShowIfUnread',
  });
  expect(mocks.query).toHaveBeenCalledTimes(1);
});
it('does not expose assignable labels before their cache records are durable', async () => {
  let persist!: (value: unknown) => void;
  mocks.persistence = new Promise((resolve) => {
    persist = resolve;
  });
  let observed!: () => void;
  const reachedPersistence = new Promise<void>((resolve) => {
    observed = resolve;
  });
  mocks.onPersistence = observed;
  const settled = vi.fn();
  const result = read().then(settled);
  await reachedPersistence;
  expect(settled).not.toHaveBeenCalled();
  persist({ revision: 1 });
  await result;
  expect(settled).toHaveBeenCalledOnce();
});
it('offers retry if normalized records could not be persisted', async () => {
  mocks.persistence = Promise.resolve(undefined);
  await expect(read()).rejects.toMatchObject({
    errors: [{ code: 'CACHE_UNAVAILABLE' }],
  });
});
