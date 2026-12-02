import { beforeEach, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  handler: undefined as
    | ((message: { type: string; data: string }) => void)
    | undefined,
  refresh: vi.fn(async () => undefined),
  invalidate: vi.fn(),
  preview: vi.fn(async () => undefined),
  host: undefined as { disabled: boolean } | undefined,
}));
vi.mock('@service-connection/websocket', () => ({
  createConnectionWebsocketEffect: (
    handler: (message: { type: string; data: string }) => void
  ) => {
    mocks.handler = handler;
  },
}));
vi.mock('@service-cognition/client', () => ({
  cognitionApiServiceClient: {},
}));
vi.mock('./client', () => ({
  queryClient: { invalidateQueries: mocks.invalidate },
}));
vi.mock('./preview', () => ({
  invalidatePreview: mocks.preview,
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupCacheHost: () => mocks.host,
}));
vi.mock('@queries/soup/graphql/active-queries', () => ({
  refreshActiveGraphqlSoupQueries: mocks.refresh,
}));

const { useChatRenameWebsocketSync } = await import('./chat');

const { historyKeys } = await import('./history/keys');
const { soupKeys } = await import('./soup/keys');

beforeEach(() => {
  mocks.refresh.mockClear();
  mocks.invalidate.mockClear();
  mocks.preview.mockClear();
  mocks.host = undefined;
});

const rename = () =>
  mocks.handler?.({
    type: 'chat_renamed',
    data: JSON.stringify({
      type: 'chat_renamed',
      chat_id: 'chat-1',
      name: 'Plans',
    }),
  });
const invalidated = () =>
  mocks.invalidate.mock.calls.map(([filters]) => filters.queryKey);

it('with a live cache, reads again only the renamed chat and its preview', () => {
  mocks.host = { disabled: false };
  useChatRenameWebsocketSync();
  rename();
  expect(invalidated()).toEqual([
    ['chat', 'chat-1'],
    ['entity', 'chatData', 'chat-1'],
  ]);
  expect(mocks.preview).toHaveBeenCalledExactlyOnceWith('chat-1');
});

it('without a live cache, also reads the history and recently viewed lists', () => {
  useChatRenameWebsocketSync();
  rename();
  expect(invalidated()).toEqual([
    ['chat', 'chat-1'],
    ['entity', 'chatData', 'chat-1'],
    historyKeys.list.queryKey,
    soupKeys.recentlyViewed._def,
  ]);
});

it('reads GraphQL lists the cache does not keep current after a chat rename', () => {
  useChatRenameWebsocketSync();
  const rename = { type: 'chat_renamed', chat_id: 'chat-1', name: 'Plans' };
  mocks.handler?.({ type: 'chat_renamed', data: JSON.stringify(rename) });
  expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith({
    unmaintainedOnly: true,
  });
});

it('reads nothing again for other messages', () => {
  useChatRenameWebsocketSync();
  mocks.handler?.({ type: 'chat_created', data: '{}' });
  expect(mocks.refresh).not.toHaveBeenCalled();
  expect(mocks.invalidate).not.toHaveBeenCalled();
});
