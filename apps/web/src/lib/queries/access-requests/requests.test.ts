import { deepEqual } from '@core/util/compareUtils';
import { type Client, createClient } from '@urql/core';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { registerActivityRevalidator } from '../activity/push-registry';
import { agentSessionKeys } from '../agent-session/keys';
import { harnessKeys } from '../harnesses/keys';
import { registerActiveGraphqlPreviewQuery } from '../preview/active-queries';
import { registerActiveGraphqlSoupQuery } from '../soup/graphql/active-queries';
import { registerInitiativeListReader } from '../soup/graphql/initiative-list-revalidation';
import { soupKeys } from '../soup/keys';
import { databasesKeys } from '../storage/keys';
import { accessRequestKeys } from './keys';
import {
  refreshAccessRequests,
  refreshAfterAccessRequestsChanged,
  refreshGrantedAccess,
} from './requests';

type State = { canReview: boolean; accessLevel?: string | null };
const mocks = vi.hoisted(() => ({
  invalidate: vi.fn(async (_filters: unknown) => {}),
  cancel: vi.fn(async (_filters: unknown) => {}),
  lists: vi.fn(),
  /** The request state cached before a push. */
  cached: vi.fn<(key: unknown) => State | undefined>(),
  /** The request state the server answers now. */
  read: vi.fn<(options: unknown) => Promise<State>>(),
  host: undefined as { disabled: boolean } | undefined,
}));
let client: Client;
vi.mock('@queries/client', () => ({
  queryClient: {
    invalidateQueries: mocks.invalidate,
    cancelQueries: mocks.cancel,
    getQueryData: mocks.cached,
    fetchQuery: mocks.read,
  },
}));
vi.mock('@service-storage/access-requests', () => ({
  accessRequestsClient: {},
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupCacheHost: () => mocks.host,
  getGraphqlSoupClient: () => client,
}));
vi.mock('../soup/normalized-cache', () => ({ invalidateAllSoup: mocks.lists }));
const disposers: Array<() => void> = [];
beforeEach(() => {
  vi.clearAllMocks();
  mocks.host = undefined;
  client = createClient({
    url: 'http://example.invalid/graphql',
    exchanges: [],
  });
});
afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
});

it('refreshes mounted lists for newly visible documents and removes revoked rows and previews', async () => {
  let granted = false;
  const rows: string[] = [];
  let preview = 'Private document';
  disposers.push(
    registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      refresh: async () => {
        rows.splice(0, rows.length, ...(granted ? ['document'] : []));
      },
    })
  );
  disposers.push(
    registerActiveGraphqlPreviewQuery({
      isEnabled: () => true,
      itemId: () => 'document',
      refresh: async () => {
        preview = granted ? 'Private document' : 'No access';
      },
    })
  );
  const activity = vi.fn<
    (entities: ReadonlySet<string> | null) => Promise<void>
  >(async () => {});
  disposers.push(
    registerActivityRevalidator({ client: () => client, refresh: activity })
  );

  granted = true;
  refreshGrantedAccess({ entityType: 'document', entityId: 'document' });
  expect(rows).toEqual(['document']);
  expect(mocks.lists).toHaveBeenCalledOnce();
  expect(activity).toHaveBeenLastCalledWith(new Set(['document']));
  granted = false;
  refreshGrantedAccess({ entityType: 'document', entityId: 'document' });
  // The list refresh coalesces behind the one still in flight and follows it.
  await vi.waitFor(() => expect(rows).toEqual([]));
  expect(preview).toBe('No access');
  expect(mocks.lists).toHaveBeenCalledTimes(2);
});

it('refreshes folder descendants and the database discovery list after sharing changes', () => {
  const preview = vi.fn(async () => {});
  const activity = vi.fn<
    (entities: ReadonlySet<string> | null) => Promise<void>
  >(async () => {});
  disposers.push(
    registerActiveGraphqlPreviewQuery({
      isEnabled: () => true,
      itemId: () => 'child',
      refresh: preview,
    })
  );
  disposers.push(
    registerActivityRevalidator({ client: () => client, refresh: activity })
  );
  refreshGrantedAccess({ entityType: 'project', entityId: 'folder' });
  expect(preview).toHaveBeenCalledOnce();
  expect(activity).toHaveBeenCalledWith(null);
  refreshGrantedAccess({ entityType: 'database', entityId: 'database' });
  expect(mocks.invalidate).toHaveBeenCalledWith({
    queryKey: databasesKeys.list.queryKey,
  });
  expect(mocks.invalidate).toHaveBeenCalledWith({
    queryKey: databasesKeys.detail('database').queryKey,
  });
});

it('tells project readers about a project the viewer gained, which no Soup patch reports', async () => {
  const reader = vi.fn(async () => {});
  disposers.push(registerInitiativeListReader(reader));
  refreshGrantedAccess({ entityType: 'document', entityId: 'document' });
  await Promise.resolve();
  expect(reader).not.toHaveBeenCalled();

  refreshGrantedAccess({ entityType: 'initiative', entityId: 'project-a' });
  await vi.waitFor(() =>
    expect(reader).toHaveBeenCalledExactlyOnceWith({
      updated: new Set(['project-a']),
      deleted: false,
      taskProjects: new Set(),
    })
  );
});

it('drops cached search answers, which only a new search filters by current access', () => {
  refreshGrantedAccess({ entityType: 'document', entityId: 'document' });
  expect(mocks.invalidate).toHaveBeenCalledWith({
    queryKey: soupKeys.search._def,
  });
});

it('reads every Soup list, kept by the cache or not: a grant publishes no Soup patch', () => {
  const maintained = vi.fn(async () => {});
  const unmaintained = vi.fn(async () => {});
  disposers.push(
    registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      cacheMaintained: () => true,
      refresh: maintained,
    }),
    registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      cacheMaintained: () => false,
      refresh: unmaintained,
    })
  );
  mocks.host = { disabled: false };
  refreshGrantedAccess({ entityType: 'document', entityId: 'document' });
  expect(maintained).toHaveBeenCalledOnce();
  expect(unmaintained).toHaveBeenCalledOnce();
});

/** Every reader an access change refreshes, counted. */
function watchAccessReaders() {
  const lists = vi.fn(async () => {});
  const previews = vi.fn(async () => {});
  const activity = vi.fn(async (_entities: ReadonlySet<string> | null) => {});
  disposers.push(
    registerActiveGraphqlSoupQuery({ isEnabled: () => true, refresh: lists }),
    registerActiveGraphqlPreviewQuery({
      isEnabled: () => true,
      itemId: () => 'document',
      refresh: previews,
    }),
    registerActivityRevalidator({ client: () => client, refresh: activity })
  );
  return {
    readAny: () =>
      lists.mock.calls.length +
        previews.mock.calls.length +
        activity.mock.calls.length +
        mocks.lists.mock.calls.length >
      0,
  };
}

const DOCUMENT = { entityType: 'document', entityId: 'document' } as const;
const requestsInvalidated = () =>
  mocks.invalidate.mock.calls.some(
    ([filters]) =>
      JSON.stringify(filters) ===
      JSON.stringify({
        queryKey: accessRequestKeys.entity('document', 'document').queryKey,
      })
  );

it('a request change refreshes only the request state', async () => {
  const readers = watchAccessReaders();
  refreshAccessRequests(DOCUMENT);
  await vi.waitFor(() => expect(requestsInvalidated()).toBe(true));
  expect(readers.readAny()).toBe(false);
  expect(mocks.invalidate).not.toHaveBeenCalledWith({
    queryKey: soupKeys.search._def,
  });
});

it('cancels a state read from before the push, then reads the state again', async () => {
  const order: string[] = [];
  mocks.cancel.mockImplementation(async () => {
    order.push('cancel');
  });
  mocks.invalidate.mockImplementation(async () => {
    order.push('invalidate');
  });
  mocks.cached.mockReturnValue({ canReview: false, accessLevel: null });
  mocks.read.mockImplementation(async () => {
    order.push('read');
    return { canReview: false, accessLevel: null };
  });
  await refreshAfterAccessRequestsChanged(DOCUMENT);
  expect(mocks.cancel).toHaveBeenCalledWith({
    queryKey: accessRequestKeys.entity('document', 'document').queryKey,
  });
  expect(order.slice(0, 3)).toEqual(['cancel', 'invalidate', 'read']);
});

it('cancels a refused session read from before a grant, then reads the session again', async () => {
  const session = {
    queryKey: agentSessionKeys.detail('session').queryKey,
    exact: true,
  };
  const order: string[] = [];
  const record = (step: string) => async (filters: unknown) => {
    if (deepEqual(filters, session)) order.push(step);
  };
  mocks.cancel.mockImplementation(record('cancel'));
  mocks.invalidate.mockImplementation(record('invalidate'));
  refreshGrantedAccess({ entityType: 'agent_session', entityId: 'session' });
  await vi.waitFor(() => expect(order).toEqual(['cancel', 'invalidate']));
});

it('a reviewer reads nothing but the request state for any push', async () => {
  const readers = watchAccessReaders();
  mocks.cached.mockReturnValue({ canReview: true, accessLevel: 'owner' });
  await refreshAfterAccessRequestsChanged(DOCUMENT);
  expect(requestsInvalidated()).toBe(true);
  expect(mocks.read).not.toHaveBeenCalled();
  expect(readers.readAny()).toBe(false);

  // Nothing cached: the state read again says the viewer reviews.
  mocks.cached.mockReturnValue(undefined);
  mocks.read.mockResolvedValue({ canReview: true, accessLevel: 'edit' });
  await refreshAfterAccessRequestsChanged(DOCUMENT);
  expect(readers.readAny()).toBe(false);
});

it('the person asking reads lists again only once their access changes', async () => {
  const readers = watchAccessReaders();
  // Their own request or its withdrawal or refusal: no access either side.
  mocks.cached.mockReturnValue({ canReview: false, accessLevel: null });
  mocks.read.mockResolvedValue({ canReview: false, accessLevel: null });
  await refreshAfterAccessRequestsChanged(DOCUMENT);
  expect(requestsInvalidated()).toBe(true);
  expect(readers.readAny()).toBe(false);

  // Approved: the state read again shows the granted level.
  mocks.read.mockResolvedValue({ canReview: false, accessLevel: 'view' });
  await refreshAfterAccessRequestsChanged(DOCUMENT);
  expect(readers.readAny()).toBe(true);
});

it('reads everything a grant changes when there is no state to compare', async () => {
  const readers = watchAccessReaders();
  mocks.cached.mockReturnValue(undefined);
  mocks.read.mockResolvedValue({ canReview: false, accessLevel: 'view' });
  await refreshAfterAccessRequestsChanged(DOCUMENT);
  expect(readers.readAny()).toBe(true);
});

it('reads everything a grant changes when the state cannot be read', async () => {
  const readers = watchAccessReaders();
  mocks.cached.mockReturnValue({ canReview: false, accessLevel: null });
  mocks.read.mockRejectedValue(new Error('offline'));
  await refreshAfterAccessRequestsChanged(DOCUMENT);
  expect(readers.readAny()).toBe(true);
});

it('refreshes a runtime request push without reading the state', async () => {
  const readers = watchAccessReaders();
  await refreshAfterAccessRequestsChanged({
    entityType: 'harness',
    entityId: 'runtime',
  });
  expect(mocks.read).not.toHaveBeenCalled();
  expect(readers.readAny()).toBe(false);
  expect(mocks.invalidate).toHaveBeenCalledWith({
    queryKey: harnessKeys.list.queryKey,
  });
});
