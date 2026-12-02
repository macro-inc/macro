import { registerActiveGraphqlSoupQuery } from '@queries/soup/graphql/active-queries';
import { SoupUpdatesDocument } from '@service-storage/graphql/generated/graphql';
import { print } from 'graphql';
import { beforeEach, expect, it, onTestFinished, vi } from 'vitest';
import {
  handleAgentSessionRenamed,
  handleAgentSessionUpdated,
} from './session-metadata-sync';

const mocks = vi.hoisted(() => ({
  host: vi.fn<() => { disabled?: boolean } | undefined>(() => ({})),
  row: vi.fn(() => ({ toPromise: async () => ({}) })),
  refreshPreviews: vi.fn(async (_sessionId?: string) => {}),
}));

vi.mock('../preview/active-queries', () => ({
  refreshActiveGraphqlPreviewQueries: mocks.refreshPreviews,
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlCacheHost: mocks.host,
  getGraphqlSoupClient: () => ({ query: mocks.row }),
}));
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/query-core');
  return { queryClient: new QueryClient() };
});

beforeEach(() => {
  vi.clearAllMocks();
});

function mountList(filters: object, maintained = false) {
  const refresh = vi.fn(async () => {});
  onTestFinished(
    registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      input: () => ({ initial: { filters } }),
      cacheMaintained: () => maintained,
      refresh,
    })
  );
  return refresh;
}

it('keeps gateway metadata updates and renames on the detail path', async () => {
  const list = mountList({
    agentSessionFilter: { literal: { include: true } },
  });
  await handleAgentSessionUpdated({ agentSessionId: 'session' });
  handleAgentSessionRenamed({ agentSessionId: 'session', name: 'New name' });
  expect(mocks.row).not.toHaveBeenCalled();
  expect(list).not.toHaveBeenCalled();
  expect(mocks.refreshPreviews.mock.calls).toEqual([['session'], ['session']]);
});

it('rereads only session lists when the cache and Soup stream are off', async () => {
  mocks.host.mockReturnValueOnce(undefined);
  const sessionList = mountList({
    agentSessionFilter: { literal: { include: true } },
  });
  const documentList = mountList({});
  await handleAgentSessionUpdated({ agentSessionId: 'session' });
  expect(sessionList).toHaveBeenCalledOnce();
  expect(documentList).not.toHaveBeenCalled();
  expect(mocks.row).not.toHaveBeenCalled();
});

it('selects updated session rows and deletions without replacing their ranked scores', () => {
  const subscription = print(SoupUpdatesDocument);
  expect(subscription).toContain('...SoupAgentSessionFields');
  expect(subscription).toContain('sessionName: name');
  expect(subscription).toContain('turnState');
  expect(subscription).toContain('archivedBy');
  expect(subscription).toContain('pullRequestId');
  expect(subscription).toContain('... on GraphqlCacheDeletion');
  expect(subscription).not.toContain('frecencyScore');
});
