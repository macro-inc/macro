import { QueryClient, QueryObserver } from '@tanstack/solid-query';
import { createEffect, createRoot, createSignal, on } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ChannelFindHit } from '../channel-find-matches';
import {
  type ChannelFindEntity,
  type ChannelFindSearchRequest,
  type ChannelLiveFind,
  createChannelLiveFindWith,
  type FindableTimelineMessage,
} from '../create-channel-live-find';

const CHANNEL = { type: 'channel', id: 'c1' } as const;
const ALICE = 'macro|alice@example.com';
const GRACE = 'macro|grace@example.com';
const DOC = 'doc-roadmap';
const MEMBERS = [
  { id: ALICE, name: 'Alice Moss' },
  { id: GRACE, name: 'Grace Hopper' },
];
const NAMES: Record<string, string> = {
  [ALICE]: 'Alice Moss',
  [GRACE]: 'Grace Hopper',
};
// Time-ordered ids, as UUIDv7s are.
const id = (n: number) =>
  `0190000${String(n).padStart(2, '0')}-0000-7000-8000-000000000000`;

type Extra = Partial<
  Pick<FindableTimelineMessage, 'sender_id' | 'mentions' | 'attachments'>
>;

const message = (
  n: number,
  content: string,
  replies: { n: number; content: string }[] = [],
  extra: Extra = {}
): FindableTimelineMessage => ({
  id: id(n),
  content,
  sender_id: ALICE,
  ...extra,
  thread: {
    preview: replies.map((reply) => ({
      id: id(reply.n),
      content: reply.content,
      sender_id: ALICE,
    })),
  },
});

const TIMELINE = [
  message(10, 'the budget is due'),
  message(11, 'unrelated', [{ n: 12, content: 'budget review in thread' }]),
  message(13, 'lunch?'),
  message(14, 'shipped it', [], { sender_id: GRACE }),
  message(15, 'ping', [], {
    mentions: [{ entity_type: 'user', entity_id: GRACE }],
  }),
  message(16, 'see this', [], {
    mentions: [{ entity_type: 'document', entity_id: DOC }],
  }),
  message(17, 'attached', [], {
    attachments: [
      {
        id: 'a1',
        entity_id: DOC,
        entity_type: 'document',
        created_at: '2026-12-01T00:00:00Z',
      },
    ],
  }),
];

/** What the stand-in channel search holds for each kind of request. */
type ServerData = {
  words?: Record<string, ChannelFindHit[]>;
  senders?: ChannelFindHit[];
  mentions?: ChannelFindHit[] | 'refused';
};

type Leg = 'words' | 'senders' | 'mentions';
const legOf = (request: ChannelFindSearchRequest): Leg =>
  request.mentions?.length ? 'mentions' : request.words ? 'words' : 'senders';

const PAGE = 2;

function mount(
  client: QueryClient,
  timelineKey: readonly unknown[],
  server: ServerData = {},
  entities: ChannelFindEntity[] = [],
  windows: {
    loaded?: boolean;
    prefetchAround?: (id: string) => Promise<void>;
    cancelAround?: (id: string) => void;
    /** Which messages are loaded, when it changes as the timeline grows. */
    isLoaded?: (id: string) => boolean;
    extendTimeline?: (direction: 'older' | 'newer') => Promise<boolean>;
  } = {}
) {
  const goToMessage = vi.fn();
  const focusMessageList = vi.fn();
  const cancelReveal = vi.fn();
  const pageRequests: {
    leg: Leg;
    page: number;
    request: ChannelFindSearchRequest;
  }[] = [];
  const root = document.createElement('div');
  document.body.append(root);
  // The loaded messages render; a step to one shows it at once.
  if (windows.loaded !== false)
    root.innerHTML = Array.from(
      { length: 20 },
      (_, n) => `<div data-message-id="${id(n)}"></div>`
    ).join('');
  return createRoot((dispose) => {
    const find = createChannelLiveFindWith(
      {
        search: (request) => {
          const [pages, setPages] = createSignal(0);
          const [fetching, setFetching] = createSignal(false);
          const hitsFor = (r: ChannelFindSearchRequest) => {
            const leg = legOf(r);
            if (leg === 'words') return server.words?.[r.words] ?? [];
            if (leg === 'senders') return server.senders ?? [];
            return server.mentions === 'refused' ? [] : (server.mentions ?? []);
          };
          const load = (r: ChannelFindSearchRequest, page: number) => {
            pageRequests.push({ leg: legOf(r), page, request: r });
            setFetching(true);
            queueMicrotask(() => {
              setPages(page);
              setFetching(false);
            });
          };
          // A new request reads its first page, as a query does.
          createEffect(
            on(request, (r) => {
              setPages(0);
              if (r) load(r, 1);
            })
          );
          return {
            answer: () => {
              const r = request();
              if (!r || pages() === 0) return undefined;
              if (legOf(r) === 'mentions' && server.mentions === 'refused')
                return undefined;
              const all = hitsFor(r);
              const hits = all.slice(0, pages() * PAGE);
              return {
                hits,
                total: all.length,
                complete: hits.length === all.length,
              };
            },
            isFetching: fetching,
            failed: () =>
              !!request() &&
              legOf(request() as ChannelFindSearchRequest) === 'mentions' &&
              server.mentions === 'refused' &&
              pages() > 0,
            fetchMore: () => {
              const r = request();
              if (r) load(r, pages() + 1);
            },
          };
        },
        namedPeople: () => () => [],
        senderName: (m) => NAMES[m.sender_id] ?? m.sender_id,
        matchingEntities: () => () => entities,
        cachedReplies: () => undefined,
        repliesVersion: () => 0,
        prefetchThread: () => {},
        prefetchAround: windows.prefetchAround ?? (async () => {}),
        cancelAround: windows.cancelAround ?? (() => {}),
      },
      {
        channelId: () => CHANNEL.id,
        viewerId: () => ALICE,
        members: () => MEMBERS,
        // The timeline as the channel reads it: find only reads it.
        loadedMessages: () =>
          client.getQueryData<FindableTimelineMessage[]>(timelineKey) ?? [],
        goToMessage,
        isMessageLoaded: (messageId) =>
          windows.isLoaded?.(messageId) ?? windows.loaded ?? true,
        ...(windows.extendTimeline
          ? { extendTimeline: windows.extendTimeline }
          : {}),
        root: () => root,
        focusMessageList,
        cancelReveal,
      }
    );
    const settle = async () => {
      await vi.advanceTimersByTimeAsync(300);
    };
    return {
      find: find as ChannelLiveFind,
      goToMessage,
      focusMessageList,
      cancelReveal,
      pageRequests,
      root,
      settle,
      dispose,
    };
  });
}

const hit = (n: number, thread?: number): ChannelFindHit =>
  thread === undefined
    ? { messageId: id(n) }
    : { messageId: id(n), threadId: id(thread) };

describe('channel find as you type', () => {
  let client: QueryClient;
  let timelineFetches: number;
  let unsubscribe: () => void;
  const timelineKey = [
    'messages',
    'messages',
    CHANNEL,
    { loadAroundMessageId: null },
  ];

  beforeEach(async () => {
    vi.useFakeTimers();
    client = new QueryClient();
    timelineFetches = 0;
    const observer = new QueryObserver(client, {
      queryKey: timelineKey,
      queryFn: async () => {
        timelineFetches += 1;
        return TIMELINE;
      },
    });
    unsubscribe = observer.subscribe(() => {});
    await vi.runAllTimersAsync();
  });

  afterEach(() => {
    unsubscribe();
    client.clear();
    vi.useRealTimers();
    document.body.innerHTML = '';
  });

  it('finds as you type without moving, refetching or invalidating the channel', async () => {
    const invalidate = vi.spyOn(client, 'invalidateQueries');
    const refetch = vi.spyOn(client, 'refetchQueries');
    const reset = vi.spyOn(client, 'resetQueries');
    const remove = vi.spyOn(client, 'removeQueries');
    const cancel = vi.spyOn(client, 'cancelQueries');
    const write = vi.spyOn(client, 'setQueryData');
    const timeline = client.getQueryData(timelineKey);
    expect(timelineFetches).toBe(1);

    const harness = mount(client, timelineKey, {
      words: { budget: [hit(12, 11), hit(10), hit(2), hit(1)] },
    });
    const { find } = harness;
    find.open();
    for (const text of ['b', 'bu', 'bud', 'budget']) {
      find.setQuery(text);
      // The loaded messages and their replies match at once.
      expect(find.resultsCount()).toBeGreaterThan(0);
    }
    expect(find.resultsCount()).toBe(2);
    expect(find.activeIndex()).toBe(0);
    // Typing asks for nothing until it rests.
    expect(harness.pageRequests).toEqual([]);

    // The search is asked once typing rests, for its first page only, and
    // gives its exact total.
    await harness.settle();
    expect(harness.pageRequests.map((r) => [r.leg, r.page])).toEqual([
      ['words', 1],
    ]);
    expect(find.resultsCount()).toBe(4);
    expect(find.resultsCountIsExact?.()).toBe(true);

    // Nothing moved and the channel's own query was never touched.
    expect(harness.goToMessage).not.toHaveBeenCalled();
    expect(timelineFetches).toBe(1);
    expect(client.getQueryData(timelineKey)).toBe(timeline);
    for (const spy of [invalidate, refetch, reset, remove, cancel, write])
      expect(spy).not.toHaveBeenCalled();
    harness.dispose();
  });

  it('steps with Enter in channel and thread order, opening a reply’s thread', async () => {
    const harness = mount(client, timelineKey);
    const { find } = harness;
    find.open();
    find.setQuery('budget');
    // Newest thread first: the reply in thread 11, then message 10.
    find.next();
    expect(harness.goToMessage).toHaveBeenLastCalledWith(id(11), id(12));
    expect(find.activeIndex()).toBe(1);
    find.next();
    expect(harness.goToMessage).toHaveBeenLastCalledWith(id(10));
    expect(find.activeIndex()).toBe(2);
    find.previous();
    expect(harness.goToMessage).toHaveBeenLastCalledWith(id(11), id(12));

    // Typing again starts over: nothing is active, and nothing moves.
    const steps = harness.goToMessage.mock.calls.length;
    find.setQuery('budget review');
    expect(find.activeIndex()).toBe(0);
    expect(harness.goToMessage.mock.calls.length).toBe(steps);
    harness.dispose();
  });

  it('reads further pages only on steps near the last match known, one at a time', async () => {
    const older = Array.from({ length: 9 }, (_, i) => hit(9 - i));
    const harness = mount(client, timelineKey, {
      words: { budget: [hit(12, 11), hit(10), ...older] },
    });
    const { find } = harness;
    find.open();
    find.setQuery('budget');
    await harness.settle();
    expect(harness.pageRequests.map((r) => r.page)).toEqual([1]);
    // Waiting reads nothing more.
    await harness.settle();
    expect(harness.pageRequests.map((r) => r.page)).toEqual([1]);
    expect(find.resultsCount()).toBe(11);

    // Each step near the end reads the next page; none while one is out.
    find.next();
    expect(harness.pageRequests.map((r) => r.page)).toEqual([1, 2]);
    find.next();
    expect(harness.pageRequests.map((r) => r.page)).toEqual([1, 2]);
    await harness.settle();
    find.next();
    expect(harness.pageRequests.map((r) => r.page)).toEqual([1, 2, 3]);
    await harness.settle();
    expect(find.activeIndex()).toBe(3);
    harness.dispose();
  });

  it('finds the sender’s name, the people mention chips name, and items by their names', async () => {
    const harness = mount(
      client,
      timelineKey,
      {
        words: { grace: [] },
        senders: [hit(14), hit(4), hit(3)],
        mentions: [hit(15), hit(2)],
      },
      [{ id: DOC, name: 'Quarterly roadmap', mentionKey: `document:${DOC}` }]
    );
    const { find } = harness;
    find.open();
    find.setQuery('grace');
    // Her own message and the one mentioning her, before any search answers.
    expect(find.resultsCount()).toBe(2);

    await harness.settle();
    const asked = Object.fromEntries(
      harness.pageRequests.map((r) => [r.leg, r.request])
    );
    expect(asked.senders?.senderIds).toEqual([GRACE]);
    expect(asked.mentions?.mentions).toEqual([`user:${GRACE}`]);
    expect(harness.pageRequests.every((r) => r.page === 1)).toBe(true);
    // Older messages from each search, merged once each, up to the senders'
    // last hit: their next page may list more before message 2. More pages
    // remain, so the count is what was found so far ("3+").
    expect(find.resultsCount()).toBe(3);
    expect(find.resultsCountIsExact?.()).toBe(false);

    find.setQuery('roadmap');
    // The mention of the document, and its attachment, which no search can
    // find: that one is found in the loaded messages only.
    expect(find.resultsCount()).toBe(2);
    expect(find.loadedOnly()).toBe(1);
    await harness.settle();
    const mentions = harness.pageRequests.filter((r) => r.leg === 'mentions');
    expect(mentions.at(-1)?.request.mentions).toEqual([`document:${DOC}`]);
    harness.dispose();
  });

  it('counts mention matches as loaded only while the server refuses mention searches', async () => {
    const harness = mount(client, timelineKey, {
      words: { grace: [] },
      senders: [hit(14)],
      mentions: 'refused',
    });
    const { find } = harness;
    find.open();
    find.setQuery('grace');
    await harness.settle();
    expect(find.resultsCount()).toBe(2);
    expect(find.loadedOnly()).toBe(1);
    harness.dispose();
  });

  it('drops a held key’s repeats while it waits at the end, and the page moves one match', async () => {
    const older = Array.from({ length: 4 }, (_, i) => hit(9 - i));
    const harness = mount(client, timelineKey, {
      words: { budget: [hit(12, 11), hit(10), ...older] },
    });
    const { find } = harness;
    find.open();
    find.setQuery('budget');
    await harness.settle();
    // Two matches listed: walk to the end, press once more, then hold.
    find.next();
    find.next();
    expect(find.activeIndex()).toBe(2);
    find.next();
    for (let i = 0; i < 6; i++) find.next({ repeat: true });
    expect(find.activeIndex()).toBe(2);
    const pagesAsked = harness.pageRequests.length;
    await harness.settle();
    // The page landed: the press moved exactly one match, the repeats none.
    expect(find.activeIndex()).toBe(3);
    expect(harness.pageRequests.length).toBe(pagesAsked);
    await harness.settle();
    expect(find.activeIndex()).toBe(3);
    // The key still held carries on from there.
    find.next({ repeat: true });
    expect(find.activeIndex()).toBe(4);
    harness.dispose();
  });

  it('moves nothing after a held key is let go at the end of the known matches', async () => {
    const harness = mount(client, timelineKey, {
      words: { budget: [hit(12, 11), hit(10), hit(9), hit(8)] },
    });
    const { find } = harness;
    find.open();
    find.setQuery('budget');
    await harness.settle();
    // The step reads page 2: the repeats while it's read are dropped.
    find.next();
    for (let i = 0; i < 4; i++) find.next({ repeat: true });
    expect(find.activeIndex()).toBe(1);
    await harness.settle();
    expect(find.activeIndex()).toBe(1);
    harness.dispose();
  });

  it('closes with Escape, stopping a step’s load and returning the focus to the message list', () => {
    const harness = mount(client, timelineKey);
    const { find } = harness;
    find.open();
    find.setQuery('budget');
    harness.root.innerHTML = '';
    find.next();
    // The match isn't rendered: the step is still loading it.
    expect(find.isRevealing?.()).toBe(true);
    find.close();
    expect(harness.cancelReveal).toHaveBeenCalledOnce();
    expect(find.isOpen()).toBe(false);
    expect(find.isRevealing?.()).toBe(false);
    expect(find.activeResult()).toBeUndefined();
    expect(harness.focusMessageList).toHaveBeenCalledOnce();
    harness.dispose();
  });
});

describe('a step to a match outside the loaded window', () => {
  let client: QueryClient;
  const timelineKey = ['timeline'];
  beforeEach(() => {
    client = new QueryClient();
    client.setQueryData(timelineKey, TIMELINE);
  });
  afterEach(() => {
    client.clear();
    document.body.innerHTML = '';
  });

  it('loads its window before moving, shows it loading, and Escape stops it before anything moves', async () => {
    let finish = () => {};
    const prefetchAround = vi.fn(
      () => new Promise<void>((resolve) => (finish = resolve))
    );
    const cancelAround = vi.fn();
    const harness = mount(client, timelineKey, {}, [], {
      loaded: false,
      prefetchAround,
      cancelAround,
    });
    const { find } = harness;
    find.open();
    find.setQuery('budget');
    find.next();
    expect(prefetchAround).toHaveBeenCalledWith(id(11));
    expect(find.isRevealing?.()).toBe(true);
    expect(harness.goToMessage).not.toHaveBeenCalled();
    find.close();
    expect(cancelAround).toHaveBeenCalledWith(id(11));
    finish();
    await Promise.resolve();
    await Promise.resolve();
    // The window arrived after Escape: the channel stays where it was.
    expect(harness.goToMessage).not.toHaveBeenCalled();
    expect(find.isRevealing?.()).toBe(false);
    harness.dispose();
  });

  it('drops a held key’s repeats until its match is on screen, so the match it names is always the one shown', async () => {
    vi.useFakeTimers();
    const finishes: (() => void)[] = [];
    const prefetchAround = vi.fn(
      (_aroundId: string) =>
        new Promise<void>((resolve) => finishes.push(resolve))
    );
    const harness = mount(client, timelineKey, {}, [], {
      loaded: false,
      prefetchAround,
    });
    const { find } = harness;
    find.open();
    find.setQuery('budget');
    find.next();
    expect(find.activeIndex()).toBe(1);
    expect(find.isRevealing?.()).toBe(true);
    // Repeats while its window loads go nowhere, and ask for nothing.
    const asked = prefetchAround.mock.calls.length;
    for (let i = 0; i < 5; i++) find.next({ repeat: true });
    for (let i = 0; i < 5; i++) find.previous({ repeat: true });
    expect(find.activeIndex()).toBe(1);
    expect(prefetchAround).toHaveBeenCalledTimes(asked);
    // The window lands and the match renders: it's shown, and the held key
    // carries on from it, one match.
    for (const finish of finishes) finish();
    await vi.advanceTimersByTimeAsync(0);
    expect(harness.goToMessage).toHaveBeenLastCalledWith(id(11), id(12));
    // Still rendering: a repeat now goes nowhere either.
    find.next({ repeat: true });
    expect(find.activeIndex()).toBe(1);
    harness.root.innerHTML = `<div data-message-id="${id(12)}"></div>`;
    await vi.advanceTimersByTimeAsync(0);
    expect(find.isRevealing?.()).toBe(false);
    find.next({ repeat: true });
    expect(find.activeIndex()).toBe(2);
    // The next match is far too: it loads, and the key waits for it again.
    expect(prefetchAround).toHaveBeenLastCalledWith(id(10));
    expect(find.isRevealing?.()).toBe(true);
    find.next({ repeat: true });
    expect(find.activeIndex()).toBe(2);
    harness.dispose();
    vi.useRealTimers();
  });

  it('drops a held key’s repeats while a page is read', async () => {
    vi.useFakeTimers();
    const harness = mount(client, timelineKey, {
      words: { budget: [hit(12, 11), hit(10), hit(9), hit(8)] },
    });
    const { find } = harness;
    find.open();
    find.setQuery('budget');
    await harness.settle();
    // The first step is near the end of the two known: it reads page 2.
    find.next();
    expect(harness.pageRequests.length).toBeGreaterThan(0);
    find.next({ repeat: true });
    expect(find.activeIndex()).toBe(1);
    await harness.settle();
    find.next({ repeat: true });
    expect(find.activeIndex()).toBe(2);
    harness.dispose();
    vi.useRealTimers();
  });

  it('reaches a near match by growing the timeline, not by loading a window, and names it only once it is shown', async () => {
    vi.useFakeTimers();
    const loaded = new Set<string>();
    const extendTimeline = vi.fn(async (_direction: 'older' | 'newer') => {
      loaded.add(id(5));
      return true;
    });
    const prefetchAround = vi.fn(async (_id: string) => {});
    const harness = mount(
      client,
      timelineKey,
      { words: { budget: [hit(5)] } },
      [],
      {
        isLoaded: (messageId) => loaded.has(messageId),
        extendTimeline,
        prefetchAround,
      }
    );
    const { find } = harness;
    find.open();
    find.setQuery('budget');
    await harness.settle();
    // In thread order: the reply in thread 11, message 10, then message 5.
    const older = 3;
    for (let step = 1; step < older; step++) {
      find.next();
      harness.root.innerHTML = `<div data-message-id="${find.activeResult()?.messageId}"></div>`;
      await vi.advanceTimersByTimeAsync(0);
    }
    const before = find.activeIndex();
    find.next();
    expect(find.shownIndex?.()).toBe(before);
    await vi.advanceTimersByTimeAsync(0);
    expect(extendTimeline).toHaveBeenCalledWith('older');
    expect(prefetchAround).not.toHaveBeenCalledWith(id(5));
    expect(harness.goToMessage).toHaveBeenLastCalledWith(id(5));
    harness.root.innerHTML = `<div data-message-id="${id(5)}"></div>`;
    await vi.advanceTimersByTimeAsync(0);
    expect(find.shownIndex?.()).toBe(older);
    harness.dispose();
    vi.useRealTimers();
  });

  it('moves once its window has loaded', async () => {
    const harness = mount(client, timelineKey, {}, [], { loaded: false });
    const { find } = harness;
    find.open();
    find.setQuery('budget');
    find.next();
    await Promise.resolve();
    await Promise.resolve();
    expect(harness.goToMessage).toHaveBeenCalledWith(id(11), id(12));
    harness.dispose();
  });
});
