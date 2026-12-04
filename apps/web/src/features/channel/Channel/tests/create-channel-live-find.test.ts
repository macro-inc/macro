import { QueryClient, QueryObserver } from '@tanstack/solid-query';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ChannelFindServerHits } from '../channel-find-matches';
import {
  type ChannelFindSearchRequest,
  type ChannelLiveFind,
  createChannelLiveFindWith,
  type FindableTimelineMessage,
} from '../create-channel-live-find';

const CHANNEL = { type: 'channel', id: 'c1' } as const;
const ALICE = 'macro|alice@example.com';
// Time-ordered ids, as UUIDv7s are.
const id = (n: number) =>
  `0190000${String(n).padStart(2, '0')}-0000-7000-8000-000000000000`;

const message = (
  n: number,
  content: string,
  replies: { n: number; content: string }[] = []
): FindableTimelineMessage => ({
  id: id(n),
  content,
  sender_id: ALICE,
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
];

type Harness = {
  find: ChannelLiveFind;
  goToMessage: ReturnType<typeof vi.fn>;
  focusMessageList: ReturnType<typeof vi.fn>;
  asked: (ChannelFindSearchRequest | undefined)[];
  answer: (hits: ChannelFindServerHits | undefined) => void;
  dispose: () => void;
};

function mount(client: QueryClient, timelineKey: readonly unknown[]): Harness {
  const goToMessage = vi.fn();
  const focusMessageList = vi.fn();
  const asked: (ChannelFindSearchRequest | undefined)[] = [];
  const [answer, setAnswer] = createSignal<ChannelFindServerHits>();
  const root = document.createElement('div');
  document.body.append(root);
  return createRoot((dispose) => {
    const find = createChannelLiveFindWith(
      {
        search: (request) => {
          const [fetching, setFetching] = createSignal(false);
          return {
            answer: () => {
              asked.push(request());
              return request() ? answer() : undefined;
            },
            isFetching: fetching,
            fetchMore: () => setFetching(false),
          };
        },
        namedPeople: () => () => [],
        cachedReplies: () => undefined,
        repliesVersion: () => 0,
        prefetchThread: () => {},
        prefetchAround: () => {},
      },
      {
        channelId: () => CHANNEL.id,
        viewerId: () => ALICE,
        members: () => [],
        // The timeline as the channel reads it: find only reads it.
        loadedMessages: () =>
          client.getQueryData<FindableTimelineMessage[]>(timelineKey) ?? [],
        goToMessage,
        isMessageLoaded: () => true,
        root: () => root,
        focusMessageList,
      }
    );
    return {
      find,
      goToMessage,
      focusMessageList,
      asked,
      answer: (hits) => setAnswer(() => hits),
      dispose,
    };
  });
}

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

    const harness = mount(client, timelineKey);
    const { find } = harness;
    find.open();
    for (const text of ['b', 'bu', 'bud', 'budget']) {
      find.setQuery(text);
      // The loaded messages and their replies match at once.
      expect(find.resultsCount()).toBeGreaterThan(0);
    }
    expect(find.resultsCount()).toBe(2);
    expect(find.activeIndex()).toBe(0);

    // The search is asked once typing rests, and fills in older matches.
    await vi.advanceTimersByTimeAsync(300);
    expect(harness.asked.at(-1)).toEqual({ words: 'budget', senderIds: [] });
    harness.answer({
      hits: [
        { messageId: id(12), threadId: id(11) },
        { messageId: id(10) },
        { messageId: id(2) },
      ],
      total: 41,
      complete: false,
    });
    expect(find.resultsCount()).toBe(41);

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

    // Older matches arriving keep the active match where it is.
    await vi.advanceTimersByTimeAsync(300);
    harness.answer({
      hits: [
        { messageId: id(12), threadId: id(11) },
        { messageId: id(10) },
        { messageId: id(2) },
      ],
      total: 3,
      complete: true,
    });
    expect(find.activeIndex()).toBe(2);
    expect(find.activeResult()?.messageId).toBe(id(10));
    find.previous();
    expect(harness.goToMessage).toHaveBeenLastCalledWith(id(11), id(12));

    // Typing again starts over: nothing is active, and nothing moves.
    const steps = harness.goToMessage.mock.calls.length;
    find.setQuery('budget review');
    expect(find.activeIndex()).toBe(0);
    expect(harness.goToMessage.mock.calls.length).toBe(steps);
    harness.dispose();
  });

  it('closes with Escape, returning the focus to the message list', () => {
    const harness = mount(client, timelineKey);
    const { find } = harness;
    find.open();
    find.setQuery('budget');
    find.next();
    find.close();
    expect(find.isOpen()).toBe(false);
    expect(find.activeResult()).toBeUndefined();
    expect(harness.focusMessageList).toHaveBeenCalledOnce();
    harness.dispose();
  });
});
