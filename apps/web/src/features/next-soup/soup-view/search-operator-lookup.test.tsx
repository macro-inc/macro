import {
  onlineManager,
  QueryClient,
  QueryClientProvider,
} from '@tanstack/solid-query';
import { createSignal, type JSX, untrack } from 'solid-js';
import { render } from 'solid-js/web';
import { afterEach, describe, expect, it, vi } from 'vitest';

const state = vi.hoisted(() => ({
  directoryFailed: false,
  inboxesPending: false,
  directory: {} as object,
  walk: (..._args: unknown[]): Promise<unknown[]> => Promise.resolve([]),
}));
const items = [
  { bucket: 'channel', id: 'launch', data: { name: 'Launch' } },
  { bucket: 'channel', id: 'beta', data: { name: 'Launch "beta"' } },
  { bucket: 'dm', id: 'dm-ana', data: { name: 'Ana Lima' } },
];

vi.mock('@core/context/quickAccess', () => ({
  useQuickAccess: () => ({
    useList: (...buckets: string[]) => ({
      items: () => items.filter((item) => buckets.includes(item.bucket)),
    }),
  }),
}));
vi.mock('@core/context/channels', () => ({
  useChannelDirectory: () => state.directory,
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|viewer@example.com',
}));
vi.mock('@queries/contacts/named-people', () => ({
  // The search text's people's names, each answered as the directory would.
  useNamedPeople:
    (_: unknown, names: () => readonly string[]) => (name: string) =>
      names().includes(name)
        ? name === 'pine'
          ? ['macro|pine@example.com']
          : name === 'slow'
            ? undefined
            : []
        : [],
}));
vi.mock('@queries/auth/use-query-account', () => ({
  useQueryAccount: () => () => account(),
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({}),
}));
vi.mock('@queries/channel/directory', () => ({
  walkCurrentJoinedChannels: (...args: unknown[]) => state.walk(...args),
}));
vi.mock('@queries/email/mail-accounts', () => ({
  useMailAccountsQuery: () => ({
    get isPending() {
      return state.inboxesPending;
    },
  }),
}));

const { createSearchOperatorLookup } = await import('./search-operator-lookup');

const [complete, setComplete] = createSignal(true);
const VIEWER = { userId: 'macro|viewer@example.com', session: 1 };
const [account, setAccount] = createSignal<typeof VIEWER | undefined>(VIEWER);

/** A new directory, and the server's walk of the joined channels, which
 * `read` answers. */
function newDirectory(read: () => Promise<unknown[]>) {
  const walk = vi.fn(read);
  state.directory = { complete, failed: () => state.directoryFailed };
  state.walk = walk;
  return walk;
}
newDirectory(() => Promise.resolve([]));

const NO_TAGS = {
  options: () => [],
  defByOption: () => new Map(),
  loading: () => false,
};
const joined = (id: string, name: string | null) => ({ id, name });

const mounted: (() => void)[] = [];
let queryClient = new QueryClient();
function mount<T>(factory: () => T): T {
  let result!: T;
  mounted.push(
    render(
      () => (
        <QueryClientProvider client={queryClient}>
          {(() => {
            // Built once: the lookup reads signals as it is created.
            result = untrack(factory);
            return null as unknown as JSX.Element;
          })()}
        </QueryClientProvider>
      ),
      document.body
    )
  );
  return result;
}
const lookupOf = (tags: Parameters<typeof createSearchOperatorLookup>[0]) =>
  mount(() => createSearchOperatorLookup(tags));

afterEach(() => {
  for (const dispose of mounted.splice(0)) dispose();
  queryClient.clear();
  queryClient = new QueryClient();
  setComplete(true);
  state.directoryFailed = false;
  state.inboxesPending = false;
  setAccount(VIEWER);
  onlineManager.setOnline(true);
});

describe('createSearchOperatorLookup', () => {
  it('reaches a DM by the name the channel list shows for it', () => {
    const lookup = lookupOf(NO_TAGS);
    expect(lookup().channels('ana lima')).toEqual(['dm-ana']);
    expect(lookup().channels('Launch')).toEqual(['launch']);
    expect(lookup().channels('launch beta')).toEqual(['beta']);
  });

  it('reaches a tag by its name as typed, quotes left out', () => {
    const lookup = lookupOf({
      options: () => [
        { id: 'plan', label: 'Q3 "Plan"' },
        { id: 'fire', label: '🔥' },
      ],
      defByOption: () =>
        new Map([
          ['plan', 'tags-1'],
          ['fire', 'tags-1'],
        ]),
      loading: () => false,
    });
    expect(lookup().tags('q3 plan')).toEqual([
      { propertyId: 'tags-1', optionId: 'plan' },
    ]);
    expect(lookup().tags('🔥')).toEqual([
      { propertyId: 'tags-1', optionId: 'fire' },
    ]);
  });

  it('says which kinds of name are still loading, each by its own source', () => {
    const pending = (tagsLoading: boolean) => {
      const lookup = lookupOf({ ...NO_TAGS, loading: () => tagsLoading });
      return (['tag', 'channel', 'inbox'] as const).filter(
        (kind) => lookup().pending?.(kind) === true
      );
    };
    expect(pending(false)).toEqual([]);
    expect(pending(true)).toEqual(['tag']);
    setComplete(false);
    expect(pending(false), 'the directory still paging').toEqual(['channel']);
    state.directoryFailed = true;
    expect(pending(false), 'a failed read waits no longer').toEqual([]);
    state.directoryFailed = false;
    state.inboxesPending = true;
    expect(pending(false)).toEqual(['channel', 'inbox']);
    onlineManager.setOnline(false);
    expect(pending(true), 'offline, nothing more will load').toEqual([]);
  });
});

describe('people named in the search text', () => {
  it('resolves the people the search text names, by name', () => {
    const lookup = mount(() =>
      createSearchOperatorLookup(
        NO_TAGS,
        () => 'assignee:Pine OR assignee:slow author:nobody'
      )
    );
    expect(lookup().people?.('pine')).toEqual(['macro|pine@example.com']);
    expect(lookup().people?.('slow'), 'still answering').toBeUndefined();
    expect(lookup().people?.('nobody')).toEqual([]);
    expect(lookup().people?.('other'), 'not in the text').toEqual([]);
  });
});

describe('a channel name typed before the directory has loaded', () => {
  it('is read from the server with every joined channel, once', async () => {
    setComplete(false);
    const read = newDirectory(() =>
      Promise.resolve([
        joined('c-field', 'Battlefield'),
        joined('dm-bo', 'Bo Chen'),
      ])
    );
    const lookup = lookupOf(NO_TAGS);
    expect(lookup().channels('battlefield')).toEqual([]);
    expect(lookup().pending?.('channel')).toBe(true);
    await vi.waitFor(() =>
      expect(lookup().channels('battlefield')).toEqual(['c-field'])
    );
    expect(lookup().channels('bo chen')).toEqual(['dm-bo']);
    // Every joined channel is in the read: a name it lacks is missing.
    expect(lookup().channels('nowhere')).toEqual([]);
    expect(lookup().pending?.('channel')).toBe(false);
    expect(read).toHaveBeenCalledOnce();
  });

  it('shares the read among the lookups of one account', async () => {
    setComplete(false);
    const read = newDirectory(() =>
      Promise.resolve([joined('c-field', 'Battlefield')])
    );
    const field = lookupOf(NO_TAGS);
    const results = lookupOf(NO_TAGS);
    field().channels('battlefield');
    results().channels('battlefield');
    await vi.waitFor(() =>
      expect(results().channels('battlefield')).toEqual(['c-field'])
    );
    expect(field().channels('battlefield')).toEqual(['c-field']);
    expect(read).toHaveBeenCalledOnce();
  });

  it('reads nothing for a name the list has, or once the directory loaded', async () => {
    const read = newDirectory(() => Promise.resolve([]));
    const loaded = lookupOf(NO_TAGS);
    expect(loaded().channels('nowhere')).toEqual([]);
    setComplete(false);
    const loading = lookupOf(NO_TAGS);
    expect(loading().channels('launch')).toEqual(['launch']);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(read).not.toHaveBeenCalled();
  });

  it('reads nothing while the account is not known yet', async () => {
    setComplete(false);
    setAccount(undefined);
    const read = newDirectory(() => Promise.resolve([]));
    const lookup = lookupOf(NO_TAGS);
    lookup().channels('battlefield');
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(read).not.toHaveBeenCalled();
    expect(lookup().pending?.('channel')).toBe(true);
  });

  it('keeps waiting for the directory when the read fails, until another Search asks', async () => {
    setComplete(false);
    const read = newDirectory(() => Promise.reject(new Error('offline')));
    const lookup = lookupOf(NO_TAGS);
    lookup().channels('battlefield');
    await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(lookup().pending?.('channel')).toBe(true);
    // The Search that asked doesn't retry; one opened later asks again.
    lookup().channels('battlefield');
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(read).toHaveBeenCalledOnce();
    const later = lookupOf(NO_TAGS);
    later().channels('battlefield');
    await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(2));
  });

  it('reads names afresh for another account', async () => {
    setComplete(false);
    const read = newDirectory(() =>
      Promise.resolve([joined('c-field', 'Battlefield')])
    );
    const lookup = lookupOf(NO_TAGS);
    lookup().channels('battlefield');
    await vi.waitFor(() =>
      expect(lookup().channels('battlefield')).toEqual(['c-field'])
    );
    setAccount({ userId: 'macro|other@example.com', session: 2 });
    // The first account's names don't answer for the second.
    expect(lookup().pending?.('channel')).toBe(true);
    lookup().channels('battlefield');
    await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(2));
  });

  it('reads afresh when the directory loads again later', async () => {
    setComplete(false);
    const read = newDirectory(() =>
      Promise.resolve([joined('c-field', 'Battlefield')])
    );
    const lookup = lookupOf(NO_TAGS);
    lookup().channels('battlefield');
    await vi.waitFor(() =>
      expect(lookup().channels('battlefield')).toEqual(['c-field'])
    );
    // Loaded: the list answers, and the names read meanwhile are forgotten.
    setComplete(true);
    expect(lookup().channels('battlefield')).toEqual([]);
    setComplete(false);
    expect(lookup().pending?.('channel')).toBe(true);
    lookup().channels('battlefield');
    await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(2));
  });
});
