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

it('with a live cache, reads again only the renamed chat, its preview and open searches', () => {
  mocks.host = { disabled: false };
  useChatRenameWebsocketSync();
  rename();
  expect(invalidated()).toEqual([
    ['chat', 'chat-1'],
    ['entity', 'chatData', 'chat-1'],
    soupKeys.search._def,
  ]);
  expect(mocks.preview).toHaveBeenCalledExactlyOnceWith('chat-1');
});

it('without a live cache, also reads the history and recently viewed lists', () => {
  useChatRenameWebsocketSync();
  rename();
  expect(invalidated()).toEqual([
    ['chat', 'chat-1'],
    ['entity', 'chatData', 'chat-1'],
    soupKeys.search._def,
    historyKeys.list.queryKey,
    soupKeys.recentlyViewed._def,
  ]);
});

it('reads only GraphQL lists that can hold a chat and the cache does not keep current', () => {
  useChatRenameWebsocketSync();
  rename();
  expect(mocks.refresh).toHaveBeenCalledExactlyOnceWith({
    unmaintainedOnly: true,
    where: expect.any(Function),
  });
  const [{ where }] = mocks.refresh.mock.calls[0] as unknown as [
    { where: (input: unknown) => boolean },
  ];
  const list = (filters: Record<string, unknown>) => ({
    initial: { filters },
  });
  const nilChat = {
    literal: { chatId: '00000000-0000-0000-0000-000000000000' },
  };
  // Unread presence, channel reads and notifications register no list input.
  expect(where(undefined)).toBe(false);
  expect(where(list({ chatFilter: nilChat }))).toBe(false);
  expect(where(list({}))).toBe(true);
  expect(where(list({ chatFilter: { literal: { chatId: 'chat-1' } } }))).toBe(
    true
  );
});

it('reads nothing again for other messages', () => {
  useChatRenameWebsocketSync();
  mocks.handler?.({ type: 'chat_created', data: '{}' });
  expect(mocks.refresh).not.toHaveBeenCalled();
  expect(mocks.invalidate).not.toHaveBeenCalled();
});
